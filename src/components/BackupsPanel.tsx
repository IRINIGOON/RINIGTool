import { useEffect, useState } from "react";
import { ArchiveRestore, RefreshCw, ShieldCheck, Trash2 } from "lucide-react";
import { api } from "../api";
import type { BackupRecord } from "../types";

interface Props {
  refreshSignal: number;
  backupsDir?: string | null;
  onNotify: (msg: string, tone?: "ok" | "err") => void;
}

export function BackupsPanel({ refreshSignal, backupsDir, onNotify }: Props) {
  const [backups, setBackups] = useState<BackupRecord[]>([]);
  const [loading, setLoading] = useState(false);

  const load = async () => {
    setLoading(true);
    try {
      const list = await api.listBackups(null);
      setBackups(list);
    } catch (e) {
      onNotify(`Gagal memuat daftar backup: ${e}`, "err");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [refreshSignal]);

  const handleRestore = async (b: BackupRecord) => {
    try {
      await api.restoreBackup(b.id);
      onNotify(`Berhasil restore backup ke ${b.originalPath}`, "ok");
      await load();
    } catch (e) {
      onNotify(`Gagal restore backup: ${e}`, "err");
    }
  };

  const handleDelete = async (id: string) => {
    try {
      await api.deleteBackup(id);
      onNotify("Backup dihapus dari folder portable.", "ok");
      await load();
    } catch (e) {
      onNotify(`Gagal menghapus backup: ${e}`, "err");
    }
  };

  return (
    <div className="flex h-full flex-col gap-3">
      <div className="flex items-center justify-between">
        <div>
          <h2 className="text-base font-semibold text-slate-100">
            Save Backups &amp; Snapshots
          </h2>
          <p className="text-xs text-slate-400">
            Semua salinan disimpan 100% portable di{" "}
            <span className="font-mono text-cyan-300">
              {backupsDir ?? "./data/backups"}
            </span>
            .
          </p>
        </div>
        <button
          onClick={load}
          className="inline-flex items-center gap-1.5 rounded-md border border-slate-700 bg-slate-800/70 px-3 py-1.5 text-xs text-slate-200 hover:bg-slate-800"
        >
          <RefreshCw className="h-3.5 w-3.5" /> Refresh
        </button>
      </div>

      <div className="flex-1 overflow-auto rounded-lg border border-slate-800 bg-[#121620]">
        <table className="w-full text-left text-xs">
          <thead className="sticky top-0 border-b border-slate-800 bg-[#0e121a] text-slate-400">
            <tr>
              <th className="px-3 py-2">Label &amp; File Asli</th>
              <th className="px-3 py-2 w-24">Tipe</th>
              <th className="px-3 py-2 w-24">Ukuran</th>
              <th className="px-3 py-2 w-40">Waktu</th>
              <th className="px-3 py-2 w-36 text-right">Aksi</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-slate-800/60">
            {loading && (
              <tr>
                <td colSpan={5} className="px-3 py-8 text-center text-slate-400">
                  Memuat riwayat backup...
                </td>
              </tr>
            )}
            {!loading && backups.length === 0 && (
              <tr>
                <td colSpan={5} className="px-3 py-10 text-center text-slate-500">
                  <ShieldCheck className="mx-auto mb-2 h-6 w-6 text-slate-600" />
                  Belum ada backup. Backup otomatis akan tercipta setiap kali kamu mengedit save file.
                </td>
              </tr>
            )}
            {backups.map((b) => (
              <tr key={b.id} className="hover:bg-slate-800/30">
                <td className="px-3 py-2">
                  <div className="font-medium text-slate-200">{b.label}</div>
                  <div
                    className="max-w-lg truncate font-mono text-[10px] text-slate-500"
                    title={b.originalPath}
                  >
                    {b.originalPath}
                  </div>
                </td>
                <td className="px-3 py-2">
                  <span
                    className={`rounded px-2 py-0.5 text-[10px] font-semibold uppercase ${
                      b.kind === "snapshot"
                        ? "bg-violet-500/20 text-violet-300"
                        : "bg-emerald-500/15 text-emerald-300"
                    }`}
                  >
                    {b.kind}
                  </span>
                </td>
                <td className="px-3 py-2 font-mono text-slate-400">
                  {(b.sizeBytes / 1024).toFixed(1)} KB
                </td>
                <td className="px-3 py-2 font-mono text-[11px] text-slate-400">
                  {new Date(b.createdAt).toLocaleString()}
                </td>
                <td className="px-3 py-2 text-right">
                  <div className="inline-flex items-center gap-1.5">
                    <button
                      onClick={() => handleRestore(b)}
                      className="inline-flex items-center gap-1 rounded bg-cyan-500/15 px-2 py-1 text-[11px] font-medium text-cyan-300 hover:bg-cyan-500/25"
                    >
                      <ArchiveRestore className="h-3 w-3" /> Restore
                    </button>
                    <button
                      onClick={() => handleDelete(b.id)}
                      className="rounded p-1 text-slate-500 hover:bg-rose-500/15 hover:text-rose-300"
                      title="Hapus Backup"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}
