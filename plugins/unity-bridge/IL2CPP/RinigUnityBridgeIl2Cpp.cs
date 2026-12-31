using System;
using System.Collections.Generic;
using System.Globalization;
using System.Net.Http;
using System.Reflection;
using System.Text;
using System.Threading;
using BepInEx;
using BepInEx.Unity.IL2CPP;
using Il2CppInterop.Runtime;
using Il2CppInterop.Runtime.Injection;
using UnityEngine;
using UnityEngine.SceneManagement;

namespace RINIGToolUnityBridge
{
    [BepInPlugin("com.irinigoon.rinigtool.unitybridge", "RINIGTool Unity Live Bridge", "0.11.0")]
    public class RinigUnityBridgeIl2CppPlugin : BasePlugin
    {
        public override void Load()
        {
            ClassInjector.RegisterTypeInIl2Cpp<RinigUnityBridgeRunner>();
            AddComponent<RinigUnityBridgeRunner>();
            Log.LogInfo("[RINIGTool] Unity IL2CPP Live Bridge v0.11.0 aktif (port 41938)");
        }
    }

    public class RinigUnityBridgeRunner : MonoBehaviour
    {
        private const string BaseUrl = "http://127.0.0.1:41938";

        public RinigUnityBridgeRunner(IntPtr ptr) : base(ptr) { }

        private sealed class LiveTarget
        {
            public string Id = "";
            public string ObjectName = "";
            public string ClassName = "";
            public string FieldName = "";
            public string FieldType = "";
            public string Category = "";
            public bool IsStatic;
            public object Instance;
            public UnityEngine.Object UnityObj;
            public PropertyInfo Prop;
            public FieldInfo Field;
            public bool Frozen;
            public string FreezeValue;
        }

        private sealed class QueuedCmd
        {
            public long Seq;
            public string Action = "";
            public string TargetId = "";
            public string Value = "";
            public string Query = "";
            public float FloatVal = 1.0f;
        }

        private readonly object _cmdLock = new object();
        private readonly Queue<QueuedCmd> _cmdQueue = new Queue<QueuedCmd>();
        private readonly Dictionary<string, LiveTarget> _targets = new Dictionary<string, LiveTarget>();
        private readonly List<LiveTarget> _targetList = new List<LiveTarget>();
        private readonly Dictionary<string, Type> _interopTypeCache = new Dictionary<string, Type>();

        private volatile bool _running = true;
        private volatile bool _connected;
        private long _lastSeenSeq;
        private long _lastAckSeq;
        private string _lastActionMsg = "Unity IL2CPP Bridge siap";
        private float _desiredTimeScale = 1.0f;
        private bool _timeScaleOverride;
        private float _nextFreezeTime;
        private float _nextHeartbeatTime;
        private bool _fieldsDirty = true;
        private string _pendingTelemetryJson;
        private readonly object _telLock = new object();

        private static readonly string[] CurrencyKeywords =
        {
            "gold", "money", "coin", "yen", "cash", "currency", "credit", "gem",
            "diamond", "crystal", "gil", "zeny", "rupee", "wallet", "fund",
            "所持金", "お金", "金", "通貨"
        };

        private static readonly string[] StatKeywords =
        {
            "hp", "mp", "sp", "stamina", "energy", "exp", "level", "lv", "atk",
            "attack", "def", "defense", "str", "agi", "dex", "luck", "point",
            "score", "skill", "mana", "heart", "life", "ammo", "power", "love",
            "affection", "favor", "trust", "lust", "lewd", "hunger", "fatigue",
            "体力", "気力", "経験値", "好感度"
        };

        private static readonly HashSet<string> SkipPropNames = new HashSet<string>(StringComparer.OrdinalIgnoreCase)
        {
            "name", "tag", "enabled", "isActiveAndEnabled", "useGUILayout", "runInEditMode",
            "hideFlags", "transform", "gameObject", "Pointer", "ObjectClass", "WasCollected",
            "destroyCancellationToken", "material", "materials", "mesh", "sharedMesh", "sharedMaterial"
        };

        private void Awake()
        {
            DontDestroyOnLoad(this.gameObject);
            var t = new Thread(NetworkLoop) { IsBackground = true, Name = "RINIGToolUnityBridgeNet" };
            t.Start();
        }

        private void OnDestroy()
        {
            _running = false;
            if (_timeScaleOverride)
            {
                try { Time.timeScale = 1.0f; } catch { }
            }
        }

        private void Update()
        {
            if (_timeScaleOverride)
            {
                if (Math.Abs(Time.timeScale - _desiredTimeScale) > 0.001f)
                {
                    Time.timeScale = _desiredTimeScale;
                }
            }

            while (true)
            {
                QueuedCmd cmd = null;
                lock (_cmdLock)
                {
                    if (_cmdQueue.Count > 0) cmd = _cmdQueue.Dequeue();
                }
                if (cmd == null) break;
                ExecuteCommand(cmd);
            }

            float now = Time.unscaledTime;
            if (now >= _nextFreezeTime)
            {
                _nextFreezeTime = now + 0.15f;
                for (int i = 0; i < _targetList.Count; i++)
                {
                    var t = _targetList[i];
                    if (t.Frozen && !string.IsNullOrEmpty(t.FreezeValue))
                    {
                        WriteTargetValue(t, t.FreezeValue, out _);
                    }
                }
            }

            if (_fieldsDirty || now >= _nextHeartbeatTime)
            {
                _nextHeartbeatTime = now + 0.6f;
                bool includeFields = _fieldsDirty;
                _fieldsDirty = false;
                string json = BuildTelemetryJson(includeFields);
                lock (_telLock) { _pendingTelemetryJson = json; }
            }
        }

        private void ExecuteCommand(QueuedCmd cmd)
        {
            try
            {
                switch (cmd.Action)
                {
                    case "set_timescale":
                        float s = Math.Clamp(cmd.FloatVal, 0f, 10f);
                        _desiredTimeScale = s;
                        _timeScaleOverride = Math.Abs(s - 1.0f) > 0.001f;
                        Time.timeScale = s;
                        _lastActionMsg = "Speed diset ke " + s.ToString("0.##", CultureInfo.InvariantCulture) + "x";
                        break;

                    case "scan_fields":
                        int count = ScanLiveFields(cmd.Query ?? "");
                        _lastActionMsg = "Auto-Scan menemukan " + count + " field live"
                            + (string.IsNullOrEmpty(cmd.Query) ? "" : " (filter: " + cmd.Query + ")");
                        _fieldsDirty = true;
                        break;

                    case "refresh_fields":
                        _fieldsDirty = true;
                        _lastActionMsg = "Nilai field diperbarui";
                        break;

                    case "set_field":
                        if (_targets.TryGetValue(cmd.TargetId ?? "", out var target))
                        {
                            if (WriteTargetValue(target, cmd.Value ?? "0", out string err))
                                _lastActionMsg = target.ClassName + "." + target.FieldName + " = " + cmd.Value;
                            else
                                _lastActionMsg = "Gagal tulis " + target.FieldName + ": " + err;
                            _fieldsDirty = true;
                        }
                        break;

                    case "freeze_field":
                        if (_targets.TryGetValue(cmd.TargetId ?? "", out var ft))
                        {
                            ft.Frozen = true;
                            ft.FreezeValue = string.IsNullOrEmpty(cmd.Value) ? ReadTargetValue(ft) : cmd.Value;
                            if (!string.IsNullOrEmpty(ft.FreezeValue))
                                WriteTargetValue(ft, ft.FreezeValue, out _);
                            _lastActionMsg = "Freeze ON: " + ft.FieldName + " = " + ft.FreezeValue;
                            _fieldsDirty = true;
                        }
                        break;

                    case "unfreeze_field":
                        if (_targets.TryGetValue(cmd.TargetId ?? "", out var uft))
                        {
                            uft.Frozen = false;
                            _lastActionMsg = "Freeze OFF: " + uft.FieldName;
                            _fieldsDirty = true;
                        }
                        break;
                }
            }
            catch (Exception ex)
            {
                _lastActionMsg = "Error: " + ex.Message;
            }
            if (cmd.Seq > _lastAckSeq) _lastAckSeq = cmd.Seq;
        }

        private Type ResolveInteropType(string fullName)
        {
            if (_interopTypeCache.TryGetValue(fullName, out var cached)) return cached;
            Type found = null;
            var assemblies = AppDomain.CurrentDomain.GetAssemblies();
            for (int i = 0; i < assemblies.Length; i++)
            {
                string an = assemblies[i].GetName().Name;
                if (ShouldSkipAssembly(an)) continue;
                try
                {
                    found = assemblies[i].GetType(fullName, false);
                    if (found != null) break;
                }
                catch { }
            }
            _interopTypeCache[fullName] = found;
            return found;
        }

        private int ScanLiveFields(string customQuery)
        {
            var oldFrozen = new Dictionary<string, string>();
            for (int i = 0; i < _targetList.Count; i++)
            {
                if (_targetList[i].Frozen && _targetList[i].FreezeValue != null)
                    oldFrozen[_targetList[i].Id] = _targetList[i].FreezeValue;
            }

            _targets.Clear();
            _targetList.Clear();

            string q = (customQuery ?? "").Trim().ToLowerInvariant();
            bool hasCustomQuery = q.Length > 0;
            const int MaxResults = 160;

            // 1. Scan active MonoBehaviours via Il2CppInterop runtime type resolution
            try
            {
                var objs = UnityEngine.Object.FindObjectsOfType(Il2CppType.Of<MonoBehaviour>());
                int inspected = 0;
                for (int i = 0; i < objs.Length && _targetList.Count < MaxResults && inspected < 450; i++)
                {
                    var uo = objs[i];
                    if (uo == null || uo.Pointer == IntPtr.Zero) continue;
                    string il2cppFullName = null;
                    try { il2cppFullName = uo.GetIl2CppType().FullName; } catch { continue; }
                    if (string.IsNullOrEmpty(il2cppFullName)) continue;
                    if (il2cppFullName.StartsWith("UnityEngine.", StringComparison.Ordinal)
                        || il2cppFullName.StartsWith("TMPro.", StringComparison.Ordinal)
                        || il2cppFullName.StartsWith("RINIGTool", StringComparison.Ordinal))
                        continue;

                    Type proxyType = ResolveInteropType(il2cppFullName);
                    if (proxyType == null) continue;
                    if (ShouldSkipAssembly(proxyType.Assembly.GetName().Name)) continue;

                    object proxyInst = null;
                    try { proxyInst = Activator.CreateInstance(proxyType, new object[] { uo.Pointer }); }
                    catch { continue; }
                    if (proxyInst == null) continue;

                    inspected++;
                    string objName = uo.name ?? proxyType.Name;
                    InspectTypeMembers(proxyType, proxyInst, uo, objName, false, q, hasCustomQuery, oldFrozen, MaxResults);
                }
            }
            catch { }

            // 2. Scan static properties/fields in Assembly-CSharp interop
            try
            {
                var assemblies = AppDomain.CurrentDomain.GetAssemblies();
                for (int a = 0; a < assemblies.Length && _targetList.Count < MaxResults; a++)
                {
                    string asmName = assemblies[a].GetName().Name;
                    if (!IsPrimaryGameAssembly(asmName)) continue;
                    Type[] types;
                    try { types = assemblies[a].GetTypes(); } catch { continue; }
                    for (int t = 0; t < types.Length && _targetList.Count < MaxResults; t++)
                    {
                        var type = types[t];
                        if (type == null || type.IsGenericTypeDefinition || type.IsEnum || type.IsInterface) continue;
                        InspectTypeMembers(type, null, null, "Static", true, q, hasCustomQuery, oldFrozen, MaxResults);
                    }
                }
            }
            catch { }

            _targetList.Sort((a, b) =>
            {
                int ca = CategoryRank(a.Category);
                int cb = CategoryRank(b.Category);
                if (ca != cb) return ca.CompareTo(cb);
                return string.Compare(a.FieldName, b.FieldName, StringComparison.OrdinalIgnoreCase);
            });

            return _targetList.Count;
        }

        private void InspectTypeMembers(
            Type type,
            object instance,
            UnityEngine.Object uo,
            string objName,
            bool isStatic,
            string query,
            bool hasCustomQuery,
            Dictionary<string, string> oldFrozen,
            int maxResults)
        {
            var flags = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly
                | (isStatic ? BindingFlags.Static : BindingFlags.Instance);

            // In Il2CppInterop, IL2CPP fields are exposed as C# Properties on the proxy class!
            try
            {
                var props = type.GetProperties(flags);
                for (int i = 0; i < props.Length && _targetList.Count < maxResults; i++)
                {
                    var p = props[i];
                    if (!p.CanRead || !p.CanWrite) continue;
                    if (p.GetIndexParameters().Length > 0) continue;
                    if (SkipPropNames.Contains(p.Name)) continue;
                    if (!IsSupportedValueType(p.PropertyType)) continue;
                    string cat = ClassifyName(p.Name, type.Name, query, hasCustomQuery);
                    if (cat == null) continue;

                    string id = (isStatic ? "SP:" : "IP:" + (uo != null ? uo.Pointer.ToInt64().ToString("X") : "0") + ":")
                        + type.Name + "." + p.Name;
                    if (_targets.ContainsKey(id)) continue;

                    var entry = new LiveTarget
                    {
                        Id = id,
                        ObjectName = objName,
                        ClassName = type.Name,
                        FieldName = p.Name,
                        FieldType = FriendlyTypeName(p.PropertyType),
                        Category = cat,
                        IsStatic = isStatic,
                        Instance = instance,
                        UnityObj = uo,
                        Prop = p,
                        Frozen = oldFrozen.ContainsKey(id),
                        FreezeValue = oldFrozen.TryGetValue(id, out var fv) ? fv : null
                    };
                    if (ReadTargetValue(entry) != null)
                    {
                        _targets[id] = entry;
                        _targetList.Add(entry);
                    }
                }
            }
            catch { }

            try
            {
                var fields = type.GetFields(flags);
                for (int i = 0; i < fields.Length && _targetList.Count < maxResults; i++)
                {
                    var f = fields[i];
                    if (f.IsLiteral || f.IsInitOnly || f.Name.StartsWith("NativeFieldInfoPtr_")) continue;
                    if (!IsSupportedValueType(f.FieldType)) continue;
                    string cat = ClassifyName(f.Name, type.Name, query, hasCustomQuery);
                    if (cat == null) continue;

                    string id = (isStatic ? "SF:" : "IF:" + (uo != null ? uo.Pointer.ToInt64().ToString("X") : "0") + ":")
                        + type.Name + "." + f.Name;
                    if (_targets.ContainsKey(id)) continue;

                    var entry = new LiveTarget
                    {
                        Id = id,
                        ObjectName = objName,
                        ClassName = type.Name,
                        FieldName = f.Name,
                        FieldType = FriendlyTypeName(f.FieldType),
                        Category = cat,
                        IsStatic = isStatic,
                        Instance = instance,
                        UnityObj = uo,
                        Field = f,
                        Frozen = oldFrozen.ContainsKey(id),
                        FreezeValue = oldFrozen.TryGetValue(id, out var fv) ? fv : null
                    };
                    if (ReadTargetValue(entry) != null)
                    {
                        _targets[id] = entry;
                        _targetList.Add(entry);
                    }
                }
            }
            catch { }
        }

        private static bool IsPrimaryGameAssembly(string name)
        {
            if (string.IsNullOrEmpty(name)) return false;
            return name.Equals("Assembly-CSharp", StringComparison.OrdinalIgnoreCase)
                || name.Equals("Assembly-CSharp-firstpass", StringComparison.OrdinalIgnoreCase);
        }

        private static bool ShouldSkipAssembly(string name)
        {
            if (string.IsNullOrEmpty(name)) return true;
            return name.StartsWith("UnityEngine", StringComparison.OrdinalIgnoreCase)
                || name.StartsWith("Unity.", StringComparison.OrdinalIgnoreCase)
                || name.StartsWith("System", StringComparison.OrdinalIgnoreCase)
                || name.StartsWith("mscorlib", StringComparison.OrdinalIgnoreCase)
                || name.StartsWith("Il2CppSystem", StringComparison.OrdinalIgnoreCase)
                || name.StartsWith("Il2Cppmscorlib", StringComparison.OrdinalIgnoreCase)
                || name.StartsWith("Il2CppInterop", StringComparison.OrdinalIgnoreCase)
                || name.StartsWith("BepInEx", StringComparison.OrdinalIgnoreCase)
                || name.StartsWith("0Harmony", StringComparison.OrdinalIgnoreCase)
                || name.StartsWith("RINIGTool", StringComparison.OrdinalIgnoreCase)
                || name.StartsWith("TMPro", StringComparison.OrdinalIgnoreCase)
                || name.StartsWith("Cinemachine", StringComparison.OrdinalIgnoreCase)
                || name.StartsWith("DOTween", StringComparison.OrdinalIgnoreCase)
                || name.StartsWith("Spine", StringComparison.OrdinalIgnoreCase)
                || name.StartsWith("Newtonsoft", StringComparison.OrdinalIgnoreCase);
        }

        private static bool IsSupportedValueType(Type t)
        {
            return t == typeof(int) || t == typeof(long) || t == typeof(float) || t == typeof(double) || t == typeof(bool);
        }

        private static string FriendlyTypeName(Type t)
        {
            if (t == typeof(int)) return "int";
            if (t == typeof(long)) return "long";
            if (t == typeof(float)) return "float";
            if (t == typeof(double)) return "double";
            if (t == typeof(bool)) return "bool";
            return t.Name;
        }

        private static string ClassifyName(string fieldName, string className, string query, bool hasCustomQuery)
        {
            string fl = fieldName.ToLowerInvariant();
            string cl = className.ToLowerInvariant();
            if (hasCustomQuery)
            {
                if (!fl.Contains(query) && !cl.Contains(query)) return null;
                for (int i = 0; i < CurrencyKeywords.Length; i++)
                    if (fl.Contains(CurrencyKeywords[i])) return "Currency";
                for (int i = 0; i < StatKeywords.Length; i++)
                    if (fl.Contains(StatKeywords[i])) return "Stats";
                return "Match";
            }

            for (int i = 0; i < CurrencyKeywords.Length; i++)
                if (fl.Contains(CurrencyKeywords[i])) return "Currency";
            for (int i = 0; i < StatKeywords.Length; i++)
                if (fl.Contains(StatKeywords[i])) return "Stats";
            return null;
        }

        private static int CategoryRank(string cat) => cat == "Currency" ? 0 : cat == "Stats" ? 1 : 2;

        private static string ReadTargetValue(LiveTarget target)
        {
            try
            {
                if (!target.IsStatic && (target.UnityObj == null || target.UnityObj.Pointer == IntPtr.Zero))
                    return null;
                object raw = target.Prop != null
                    ? target.Prop.GetValue(target.IsStatic ? null : target.Instance, null)
                    : (target.Field != null ? target.Field.GetValue(target.IsStatic ? null : target.Instance) : null);
                if (raw == null) return null;
                if (raw is float f) return f.ToString("0.###", CultureInfo.InvariantCulture);
                if (raw is double d) return d.ToString("0.###", CultureInfo.InvariantCulture);
                if (raw is bool b) return b ? "true" : "false";
                return Convert.ToString(raw, CultureInfo.InvariantCulture);
            }
            catch
            {
                return null;
            }
        }

        private static bool WriteTargetValue(LiveTarget target, string valStr, out string error)
        {
            error = null;
            try
            {
                if (!target.IsStatic && (target.UnityObj == null || target.UnityObj.Pointer == IntPtr.Zero))
                {
                    error = "Objek sudah tidak aktif (scene berubah)";
                    return false;
                }
                Type destType = target.Prop != null ? target.Prop.PropertyType : target.Field.FieldType;
                object parsed = ConvertValue(destType, valStr);
                if (target.Prop != null)
                    target.Prop.SetValue(target.IsStatic ? null : target.Instance, parsed, null);
                else
                    target.Field.SetValue(target.IsStatic ? null : target.Instance, parsed);
                return true;
            }
            catch (Exception ex)
            {
                error = ex.Message;
                return false;
            }
        }

        private static object ConvertValue(Type destType, string valStr)
        {
            string s = (valStr ?? "").Trim();
            if (destType == typeof(int)) return (int)Math.Round(double.Parse(s, CultureInfo.InvariantCulture));
            if (destType == typeof(long)) return (long)Math.Round(double.Parse(s, CultureInfo.InvariantCulture));
            if (destType == typeof(float)) return float.Parse(s, CultureInfo.InvariantCulture);
            if (destType == typeof(double)) return double.Parse(s, CultureInfo.InvariantCulture);
            if (destType == typeof(bool)) return s.Equals("true", StringComparison.OrdinalIgnoreCase) || s == "1";
            throw new InvalidOperationException("Tipe tidak didukung: " + destType.Name);
        }

        private string BuildTelemetryJson(bool includeFields)
        {
            string sceneName = "";
            try { sceneName = SceneManager.GetActiveScene().name ?? ""; } catch { }
            string gameName = "";
            try { gameName = Application.productName ?? ""; } catch { }

            var sb = new StringBuilder(includeFields ? 4096 : 256);
            sb.Append('{');
            sb.Append("\"gameName\":\"").Append(EscapeJson(gameName)).Append("\",");
            sb.Append("\"backend\":\"IL2CPP\",");
            sb.Append("\"sceneName\":\"").Append(EscapeJson(sceneName)).Append("\",");
            sb.Append("\"timeScale\":").Append(Time.timeScale.ToString("0.###", CultureInfo.InvariantCulture)).Append(',');
            sb.Append("\"lastAckSeq\":").Append(_lastAckSeq).Append(',');
            sb.Append("\"lastActionMsg\":\"").Append(EscapeJson(_lastActionMsg)).Append("\",");
            sb.Append("\"fieldCount\":").Append(_targetList.Count);
            if (includeFields)
            {
                sb.Append(",\"fields\":[");
                bool first = true;
                for (int i = 0; i < _targetList.Count; i++)
                {
                    var t = _targetList[i];
                    string cur = ReadTargetValue(t);
                    if (cur == null) continue;
                    if (!first) sb.Append(',');
                    first = false;
                    sb.Append('{');
                    sb.Append("\"id\":\"").Append(EscapeJson(t.Id)).Append("\",");
                    sb.Append("\"objectName\":\"").Append(EscapeJson(t.ObjectName)).Append("\",");
                    sb.Append("\"className\":\"").Append(EscapeJson(t.ClassName)).Append("\",");
                    sb.Append("\"fieldName\":\"").Append(EscapeJson(t.FieldName)).Append("\",");
                    sb.Append("\"fieldType\":\"").Append(EscapeJson(t.FieldType)).Append("\",");
                    sb.Append("\"category\":\"").Append(EscapeJson(t.Category)).Append("\",");
                    sb.Append("\"isStatic\":").Append(t.IsStatic ? "true" : "false").Append(',');
                    sb.Append("\"frozen\":").Append(t.Frozen ? "true" : "false").Append(',');
                    sb.Append("\"value\":\"").Append(EscapeJson(cur)).Append("\"");
                    sb.Append('}');
                }
                sb.Append(']');
            }
            sb.Append('}');
            return sb.ToString();
        }

        private void NetworkLoop()
        {
            using var http = new HttpClient { Timeout = TimeSpan.FromMilliseconds(1500) };
            while (_running)
            {
                try
                {
                    string payload = null;
                    lock (_telLock)
                    {
                        payload = _pendingTelemetryJson;
                        _pendingTelemetryJson = null;
                    }
                    if (payload != null)
                    {
                        using var content = new StringContent(payload, Encoding.UTF8, "application/json");
                        using var res = http.PostAsync(BaseUrl + "/unity/telemetry", content).GetAwaiter().GetResult();
                        _connected = res.IsSuccessStatusCode;
                    }

                    string resp = http.GetStringAsync(BaseUrl + "/unity/poll?ack=" + _lastAckSeq).GetAwaiter().GetResult();
                    if (!string.IsNullOrEmpty(resp))
                    {
                        _connected = true;
                        ParseAndEnqueueCommands(resp);
                    }
                }
                catch
                {
                    _connected = false;
                }
                Thread.Sleep(_connected ? 450 : 1200);
            }
        }

        private void ParseAndEnqueueCommands(string json)
        {
            int idx = json.IndexOf("\"commands\":[", StringComparison.Ordinal);
            if (idx < 0) return;
            idx += 12;
            while (idx < json.Length)
            {
                int objStart = json.IndexOf('{', idx);
                if (objStart < 0) break;
                int objEnd = FindMatchingBrace(json, objStart);
                if (objEnd < 0) break;
                string obj = json.Substring(objStart, objEnd - objStart + 1);
                idx = objEnd + 1;

                long seq = ExtractLong(obj, "seq");
                if (seq <= _lastSeenSeq) continue;
                _lastSeenSeq = seq;

                var cmd = new QueuedCmd
                {
                    Seq = seq,
                    Action = ExtractString(obj, "action"),
                    TargetId = ExtractString(obj, "targetId"),
                    Value = ExtractString(obj, "value"),
                    Query = ExtractString(obj, "query"),
                    FloatVal = ExtractFloat(obj, "floatVal", 1.0f)
                };
                lock (_cmdLock) { _cmdQueue.Enqueue(cmd); }
            }
        }

        private static int FindMatchingBrace(string s, int start)
        {
            int depth = 0;
            bool inStr = false;
            for (int i = start; i < s.Length; i++)
            {
                char c = s[i];
                if (c == '"' && (i == 0 || s[i - 1] != '\\')) inStr = !inStr;
                else if (!inStr)
                {
                    if (c == '{') depth++;
                    else if (c == '}')
                    {
                        depth--;
                        if (depth == 0) return i;
                    }
                }
            }
            return -1;
        }

        private static string ExtractString(string obj, string key)
        {
            string pat = "\"" + key + "\":\"";
            int i = obj.IndexOf(pat, StringComparison.Ordinal);
            if (i < 0) return "";
            i += pat.Length;
            var sb = new StringBuilder();
            while (i < obj.Length)
            {
                char c = obj[i++];
                if (c == '\\' && i < obj.Length)
                {
                    char n = obj[i++];
                    if (n == '"' || n == '\\' || n == '/') sb.Append(n);
                    else if (n == 'n') sb.Append('\n');
                    else if (n == 'r') sb.Append('\r');
                    else if (n == 't') sb.Append('\t');
                    else if (n == 'u' && i + 4 <= obj.Length)
                    {
                        if (int.TryParse(obj.Substring(i, 4), NumberStyles.HexNumber, CultureInfo.InvariantCulture, out int code))
                            sb.Append((char)code);
                        i += 4;
                    }
                }
                else if (c == '"') break;
                else sb.Append(c);
            }
            return sb.ToString();
        }

        private static long ExtractLong(string obj, string key)
        {
            string pat = "\"" + key + "\":";
            int i = obj.IndexOf(pat, StringComparison.Ordinal);
            if (i < 0) return 0;
            i += pat.Length;
            int j = i;
            while (j < obj.Length && (char.IsDigit(obj[j]) || obj[j] == '-')) j++;
            long.TryParse(obj.Substring(i, j - i), NumberStyles.Integer, CultureInfo.InvariantCulture, out long v);
            return v;
        }

        private static float ExtractFloat(string obj, string key, float fallback)
        {
            string pat = "\"" + key + "\":";
            int i = obj.IndexOf(pat, StringComparison.Ordinal);
            if (i < 0) return fallback;
            i += pat.Length;
            int j = i;
            while (j < obj.Length && (char.IsDigit(obj[j]) || obj[j] == '-' || obj[j] == '.')) j++;
            return float.TryParse(obj.Substring(i, j - i), NumberStyles.Float, CultureInfo.InvariantCulture, out float v) ? v : fallback;
        }

        private static string EscapeJson(string s)
        {
            if (string.IsNullOrEmpty(s)) return "";
            var sb = new StringBuilder(s.Length + 8);
            for (int i = 0; i < s.Length; i++)
            {
                char c = s[i];
                if (c == '"') sb.Append("\\\"");
                else if (c == '\\') sb.Append("\\\\");
                else if (c == '\n') sb.Append("\\n");
                else if (c == '\r') sb.Append("\\r");
                else if (c == '\t') sb.Append("\\t");
                else if (c < 0x20) sb.Append("\\u").Append(((int)c).ToString("x4"));
                else sb.Append(c);
            }
            return sb.ToString();
        }
    }
}
