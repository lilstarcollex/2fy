import { useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Download, LoaderCircle, Upload } from "lucide-react";
import { SecretInput } from "@/components/AccountDialog";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";

type BackupProps = {
  count: number;
  onImported: () => void;
};
type Mode = "import" | "export";
type ImportResult = { added: number; skipped: number };

export function BackupActions({ count, onImported }: BackupProps) {
  const [mode, setMode] = useState<Mode | null>(null);
  return (
    <div className="flex gap-2">
      <Button variant="outline" size="sm" onClick={() => setMode("import")}><Upload />Импорт</Button>
      <Button variant="outline" size="sm" disabled={!count} onClick={() => setMode("export")}><Download />Экспорт</Button>
      {mode && (
        <BackupDialog mode={mode} count={count} onImported={onImported} onClose={() => setMode(null)} />
      )}
    </div>
  );
}

function BackupDialog({ mode, count, onImported, onClose }: BackupProps & { mode: Mode; onClose: () => void }) {
  const exporting = mode === "export";
  const [password, setPassword] = useState("");
  const [repeat, setRepeat] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [result, setResult] = useState("");

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    if (exporting && Array.from(password.trim()).length < 12) {
      setError("Придумайте пароль длиной от 12 символов.");
      return;
    }
    if (exporting && password !== repeat) {
      setError("Пароли не совпадают.");
      return;
    }
    setError("");
    setBusy(true);
    try {
      if (exporting) {
        const total = await invoke<number | null>("export_accounts", { password });
        if (total === null) return;
        setResult(`В зашифрованном файле сохранено аккаунтов — ${total}. Для восстановления понадобится пароль копии.`);
      } else {
        const summary = await invoke<ImportResult | null>("import_accounts", { password });
        if (summary === null) return;
        setResult(`Добавлено аккаунтов — ${summary.added}. Пропущено совпадений — ${summary.skipped}.`);
        onImported();
      }
      setPassword("");
      setRepeat("");
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Dialog open onOpenChange={(open) => { if (!open && !busy) onClose(); }}>
      <DialogContent className="account-dialog" showCloseButton={!busy}>
        <DialogHeader>
          <DialogTitle>
            {exporting ? (result ? "Копия сохранена" : "Экспорт всех аккаунтов")
              : (result ? "Импорт завершён" : "Импорт аккаунтов")}
          </DialogTitle>
          <DialogDescription>
            {result || (exporting
              ? `В копию войдут все аккаунты (${count}), включая 2FA-ключи, сайты, логины и пароли. Без пароля копии восстановить данные из файла не получится.`
              : "Введите пароль копии и выберите файл .2fabak. Текущие аккаунты сохранятся, точные совпадения будут пропущены.")}
          </DialogDescription>
        </DialogHeader>
        {result ? (
          <DialogFooter><Button onClick={onClose}>Готово</Button></DialogFooter>
        ) : (
          <form onSubmit={submit} className="form-stack" autoComplete="off">
            <div className="field-stack">
              <Label htmlFor="backup-password">Пароль резервной копии</Label>
              <SecretInput id="backup-password" label="пароль копии" required autoFocus disabled={busy}
                placeholder={exporting ? "Минимум 12 символов" : "Пароль, заданный при экспорте"}
                value={password} onChange={(e) => { setPassword(e.target.value); setError(""); }} />
            </div>
            {exporting && (
              <div className="field-stack">
                <Label htmlFor="backup-repeat">Повторите пароль</Label>
                <SecretInput id="backup-repeat" label="повтор пароля" required disabled={busy}
                  value={repeat} onChange={(e) => { setRepeat(e.target.value); setError(""); }} />
              </div>
            )}
            {error && <p role="alert" className="form-error">{error}</p>}
            <DialogFooter>
              <Button type="button" variant="outline" disabled={busy} onClick={onClose}>Отмена</Button>
              <Button type="submit" disabled={busy || !password || (exporting && !repeat)}>
                {busy && <LoaderCircle className="animate-spin" />}
                {exporting ? "Сохранить копию…" : "Выбрать файл…"}
              </Button>
            </DialogFooter>
          </form>
        )}
      </DialogContent>
    </Dialog>
  );
}
