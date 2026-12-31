export interface AppInfo {
  version: string;
  portableDataDir: string;
  backupsDir: string;
  cheatTablesDir: string;
  dbPath: string;
  rpgmBridgePort: number;
}

export interface DropHandleResult {
  kind: "game" | "save_file";
  game: GameRecord | null;
  detected: DetectedEngine | null;
  savePath: string | null;
}

export interface GameRecord {
  id: string;
  name: string;
  installDir: string;
  exePath: string | null;
  engine: string;
  engineDetail: string;
  saveDir: string | null;
  tags: string[];
  favorite: boolean;
  notes: string;
  launchArgs: string;
  useLocaleEmulator: boolean;
  localeProfile: string;
  playtimeSeconds: number;
  lastPlayed: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface LocaleEmulatorStatus {
  detectedPath: string | null;
  source: "custom" | "auto" | "not_found";
}

export interface SmartLaunchResult {
  launched: boolean;
  spawnedPid: number | null;
  processName: string | null;
  usedLocaleEmulator: boolean;
  bridgeInstalled: boolean;
  recommendedCheatTab: "rpgm" | "memory" | "unity" | "classic" | null;
  message: string;
}

export interface SaveFileCandidate {
  path: string;
  fileName: string;
  sizeBytes: number;
  modifiedAt: string;
  formatHint: string;
}

export interface UnityInfo {
  backend: string;
  companyName: string | null;
  productName: string | null;
  dataDir: string | null;
  bepinexInstalled: boolean;
  locallowSaveDir: string | null;
  registryKey: string | null;
}

export interface NwPackageInfo {
  nwPath: string;
  kind: string; // "rpgm_mz" | "rpgm_mv" | "construct" | "nwjs_generic"
  title: string | null;
  packageName: string | null;
  entryCount: number;
  sizeBytes: number;
  hasBackup: boolean;
  isUnpacked: boolean;
  userDataDir: string | null;
}

export interface DetectedEngine {
  name: string;
  installDir: string;
  exePath: string | null;
  engine: string;
  engineDetail: string;
  saveDir: string | null;
  saveFiles: SaveFileCandidate[];
  unityInfo: UnityInfo | null;
  nwInfo: NwPackageInfo | null;
}

export interface BackupRecord {
  id: string;
  gameId: string | null;
  originalPath: string;
  backupPath: string;
  label: string;
  kind: string;
  sizeBytes: number;
  sha256: string;
  createdAt: string;
}

export interface RpgmActorView {
  id: number;
  name: string;
  nickname: string;
  level: number;
  hp: number;
  mp: number;
  tp: number;
  paramPlus: number[];
}

export interface RpgmInventoryEntry {
  id: number;
  name: string;
  quantity: number;
}

export interface RpgmCatalogItem {
  id: number;
  name: string;
}

export interface RpgmSwitchEntry {
  id: number;
  name: string;
  value: boolean;
}

export interface RpgmVariableEntry {
  id: number;
  name: string;
  value: unknown;
}

export interface RpgmSaveView {
  path: string;
  format: string;
  gold: number;
  steps: number;
  actors: RpgmActorView[];
  items: RpgmInventoryEntry[];
  weapons: RpgmInventoryEntry[];
  armors: RpgmInventoryEntry[];
  itemCatalog: RpgmCatalogItem[];
  weaponCatalog: RpgmCatalogItem[];
  armorCatalog: RpgmCatalogItem[];
  switches: RpgmSwitchEntry[];
  variables: RpgmVariableEntry[];
  rawJson: unknown;
}

export interface RpgmSavePatch {
  gold: number | null;
  steps: number | null;
  actors: {
    id: number;
    level: number | null;
    hp: number | null;
    mp: number | null;
    tp: number | null;
    paramPlus: number[] | null;
  }[];
  items: { id: number; quantity: number }[];
  weapons: { id: number; quantity: number }[];
  armors: { id: number; quantity: number }[];
  switches: { id: number; value: boolean }[];
  variables: { id: number; value: unknown }[];
}

export interface DiffEntry {
  field: string;
  before: string;
  after: string;
}

export interface SaveApplyResult {
  backup: BackupRecord;
  diffs: DiffEntry[];
}

export interface UnityPrefEntry {
  rawKey: string;
  displayKey: string;
  valueType: string;
  value: string;
}

export interface UnityPrefsBundle {
  registryPath: string;
  entries: UnityPrefEntry[];
}

export interface UniversalSaveView {
  path: string;
  codec: string;
  editable: boolean;
  sizeBytes: number;
  jsonContent: unknown | null;
  textContent: string | null;
  hexPreview: string | null;
}

// Phase 2 / 6 / 8: Memory Scanner Pro Types
export type ValueType =
  | "i32"
  | "i64"
  | "f32"
  | "f64"
  | "u8"
  | "rgss"
  | "xori32"
  | "utf8"
  | "utf16"
  | "aob";
export type ScanMode =
  | "exact"
  | "increased"
  | "decreased"
  | "changed"
  | "unchanged"
  | "greaterthan"
  | "lessthan"
  | "between"
  | "unknowninitial";

export interface ProcessInfo {
  pid: number;
  name: string;
  memoryMb: number;
}

export interface ScanResultItem {
  address: string;
  value: string;
  previousValue: string;
}

export interface ScanResponse {
  totalMatches: number;
  truncated: boolean;
  valueType: ValueType;
  items: ScanResultItem[];
  isUnknownSnapshot: boolean;
  snapshotMb: number | null;
}

export interface WatchEntry {
  id: string;
  label: string;
  address: string;
  valueType: ValueType;
  currentValue: string;
  frozen: boolean;
  freezeValue: string;
  pointerModule?: string | null;
  pointerBaseOffset?: number | null;
  pointerOffsets?: number[];
}

export interface HotkeyConfig {
  enabled: boolean;
  pauseKey: string;
  slowKey: string;
  freezeKey: string;
}

export interface PointerChainResult {
  moduleName: string;
  baseOffset: number;
  offsets: number[];
  resolvedAddress: string;
  displayChain: string;
}

export interface CheatTableFile {
  name: string;
  processName: string;
  updatedAt: string;
  entries: WatchEntry[];
}

export interface MemoryScannerState {
  attachedPid: number | null;
  attachedName: string | null;
  valueType: ValueType;
  watchlist: WatchEntry[];
  scanResponse: ScanResponse | null;
  canUndoWrite: boolean;
  speedRate: number;
  hotkeys: HotkeyConfig;
  pointerResults: PointerChainResult[];
}

// Phase 2: RPGM Local Live Bridge Types
export interface RpgmBridgeCheats {
  godMode: boolean;
  oneHitKill: boolean;
  damageMultiplier: number;
  speedMultiplier: number;
  freeShop: boolean;
  unlimitedItems: boolean;
}

export interface LiveActorInfo {
  id: number;
  name: string;
  level: number;
  exp: number;
  hp: number;
  mhp: number;
  mp: number;
  mmp: number;
  atk: number;
  def: number;
  mat: number;
  mdf: number;
  agi: number;
  luk: number;
  paramPlus: number[];
  stateCount: number;
}

export interface LiveInventoryItem {
  id: number;
  name: string;
  count: number;
  price: number;
}

export interface LiveSwitchInfo {
  id: number;
  name: string;
  value: boolean;
}

export interface LiveVariableInfo {
  id: number;
  name: string;
  value: unknown;
}

export interface RpgmLiveTelemetry {
  connected: boolean;
  gameTitle: string;
  engine: string;
  sceneName: string;
  inTitleOrLoading: boolean;
  lastAckSeq: number;
  lastActionMsg: string;
  gold: number;
  mapId: number;
  inBattle: boolean;
  aliveEnemies: number;
  party: LiveActorInfo[];
  items: LiveInventoryItem[];
  weapons: LiveInventoryItem[];
  armors: LiveInventoryItem[];
  switches: LiveSwitchInfo[];
  variables: LiveVariableInfo[];
  lastSeenAt: string | null;
}

export interface RpgmBridgeStatus {
  serverPort: number;
  cheats: RpgmBridgeCheats;
  telemetry: RpgmLiveTelemetry;
  pendingActions: number;
}

export interface BridgeInstallStatus {
  installed: boolean;
  pluginPath: string | null;
  hasBackup: boolean;
}

// Phase 2: Unity BepInEx Types
export interface BepInExPluginEntry {
  fileName: string;
  path: string;
  enabled: boolean;
  sizeBytes: number;
}

export interface BepInExStatus {
  installDir: string;
  backend: string;
  arch: string;
  bepinexInstalled: boolean;
  installedVersion: string | null;
  unityExplorerInstalled: boolean;
  pluginsDir: string;
  plugins: BepInExPluginEntry[];
  logTail: string | null;
}

// Phase 2.5: RGSS (XP/VX/VXAce), Unreal GVAS, Godot, Wolf RPG
export interface RgssActorView {
  id: number;
  name: string;
  level: number;
  hp: number;
  mp: number;
  exp: number;
}

export interface RgssSaveView {
  path: string;
  variant: string;
  streamCount: number;
  gold: number;
  steps: number;
  actors: RgssActorView[];
  switches: { id: number; value: boolean }[];
  variables: { id: number; value: number }[];
}

export interface RgssSavePatch {
  gold: number | null;
  steps: number | null;
  actors: {
    id: number;
    level: number | null;
    hp: number | null;
    mp: number | null;
    exp: number | null;
  }[];
  switches: { id: number; value: boolean }[];
  variables: { id: number; value: number }[];
}

export interface GvasProperty {
  id: string;
  path: string;
  propType: string;
  value: string;
  valueOffset: number;
  valueLen: number;
  sizeOffset: number;
}

export interface GvasSaveView {
  path: string;
  saveGameVersion: number;
  engineVersion: string;
  saveGameClass: string;
  properties: GvasProperty[];
}

export interface GvasPatchEntry {
  propType: string;
  valueOffset: number;
  valueLen: number;
  sizeOffset: number;
  newValue: string;
}

export interface GodotConfigEntry {
  section: string;
  key: string;
  value: string;
}

export interface GodotConfigView {
  path: string;
  entries: GodotConfigEntry[];
}

export interface GodotProjectSaves {
  projectName: string;
  dir: string;
  files: SaveFileCandidate[];
}

export interface WolfSaveView {
  path: string;
  sizeBytes: number;
  headerHex: string;
  isLikelyObfuscated: boolean;
  extractedStrings: string[];
}

export interface WolfIntMatch {
  offset: number;
  offsetHex: string;
  value: number;
}

// v0.11.0: Unity Live Bridge (BepInEx Mono + IL2CPP)
export interface UnityLiveField {
  id: string;
  objectName: string;
  className: string;
  fieldName: string;
  fieldType: string;
  category: string; // "Currency" | "Stats" | "Match"
  isStatic: boolean;
  frozen: boolean;
  value: string;
}

export interface UnityBridgeStatus {
  serverRunning: boolean;
  port: number;
  connected: boolean;
  secondsSinceSeen: number | null;
  gameName: string;
  backend: string;
  sceneName: string;
  timeScale: number;
  lastActionMsg: string;
  fields: UnityLiveField[];
}

export interface UnityBridgeInstallStatus {
  backend: string;
  bepinexInstalled: boolean;
  bridgeInstalled: boolean;
  pluginPath: string;
}

// v0.11.0: RGSS (XP/VX/Ace) & Wolf RPG Auto-Live Inspector
export interface WolfBasicDataEntry {
  source: string;
  typeIndex: number;
  typeName: string;
  fieldName: string;
  category: string;
}

export interface WolfBasicDataReport {
  installDir: string;
  foundFiles: string[];
  totalEntries: number;
  highlightedCount: number;
  entries: WolfBasicDataEntry[];
}

export interface RgssProcessInfo {
  pid: number;
  detected: boolean;
  rgssVersion: string;
  dllName: string | null;
  baseAddress: string | null;
}

export interface AutoLocateMatch {
  address: string;
  currentValue: number;
  secondaryAddress: string | null;
  secondaryValue: number | null;
  byteDistance: number;
  encoding: string;
  note: string;
}

export interface AutoLocateResponse {
  pid: number;
  scannedMb: number;
  durationMs: number;
  primaryTarget: number;
  secondaryTarget: number | null;
  matches: AutoLocateMatch[];
  summary: string;
}

