import { useState, type ClipboardEvent, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Eye, EyeOff, LoaderCircle } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";

export type Account = {
  id: string;
  name: string;
  website: string;
  login: string;
  hasPassword: boolean;
};

type AccountDialogProps = {
  account?: Account;
  onClose: () => void;
  onSaved: () => void;
};

export function SecretInput({ label, ...props }: React.ComponentProps<typeof Input> & { label: string }) {
  const [visible, setVisible] = useState(false);
  return (
    <div className="secret-input">
      <Input {...props} type={visible ? "text" : "password"} autoComplete="new-password" spellCheck={false} />
      <Button
        type="button" size="icon-sm" variant="ghost" disabled={props.disabled}
        aria-label={`${visible ? "Скрыть" : "Показать"} ${label}`}
        onClick={() => setVisible(!visible)}
      >
        {visible ? <EyeOff /> : <Eye />}
      </Button>
    </div>
  );
}

export function AccountDialog({ account, onClose, onSaved }: AccountDialogProps) {
  const [name, setName] = useState(account?.name ?? "");
  const [website, setWebsite] = useState(account?.website ?? "");
  const [login, setLogin] = useState(account?.login ?? "");
  const [password, setPassword] = useState("");
  const [secret, setSecret] = useState("");
  const [removePassword, setRemovePassword] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  function pasteCredentials(event: ClipboardEvent<HTMLInputElement>) {
    const text = event.clipboardData.getData("text").replace(/\r?\n$/, "");
    // Split at the outer separators so a slash inside the password is preserved.
    const parts = text.match(/^([^\r\n]+)\r?\n([^\r\n]+)\r?\n([^\r\n]+)$/)
      ?? text.match(/^([^\t]+)\t(.+)\t([^\t]+)$/)
      ?? text.match(/^([^/]+)\/(.+)\/([^/]+)$/);
    if (!parts) {
      if (/[\r\n\t]/.test(text)) {
        event.preventDefault();
        setError("Вставьте три значения по порядку — логин, пароль и 2FA-ключ.");
      }
      return;
    }
    event.preventDefault();
    setLogin(parts[1].trim());
    setPassword(parts[2]);
    setSecret(parts[3].trim());
    setRemovePassword(false);
    setError("");
  }

  async function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setBusy(true);
    setError("");
    try {
      await invoke("save_account", {
        input: {
          id: account?.id ?? null, name, website, login, secret,
          password: removePassword ? "" : password || null,
        },
      });
      onSaved();
    } catch (reason) {
      setError(String(reason));
      setBusy(false);
    }
  }

  return (
    <Dialog open onOpenChange={(open) => { if (!open && !busy) onClose(); }}>
      <DialogContent className="account-dialog">
        <DialogHeader>
          <DialogTitle>{account ? "Изменить аккаунт" : "Новый аккаунт"}</DialogTitle>
          <DialogDescription>
            {account
              ? "Оставьте пароль и 2FA-ключ пустыми, чтобы сохранить прежние значения."
              : "Достаточно названия и 2FA-ключа. Остальные поля можно заполнить позже."}
          </DialogDescription>
        </DialogHeader>
        <form onSubmit={save} className="form-stack" autoComplete="off">
          <div className="field-stack">
            <Label htmlFor="account-name">Название</Label>
            <Input id="account-name" autoFocus required placeholder="Например, GitHub · Работа" value={name} onChange={(e) => setName(e.target.value)} />
          </div>
          <div className="field-stack">
            <Label htmlFor="account-website">Сайт</Label>
            <Input id="account-website" inputMode="url" spellCheck={false} placeholder="https://github.com/login" value={website} onChange={(e) => setWebsite(e.target.value)} />
          </div>
          <div className="field-stack">
            <Label htmlFor="account-login">Логин</Label>
            <Input id="account-login" spellCheck={false} aria-describedby="paste-hint" placeholder="Логин или почта" value={login} onChange={(e) => setLogin(e.target.value)} onPaste={pasteCredentials} />
            <p className="field-hint" id="paste-hint">Сюда можно вставить логин/пароль/2FA-ключ или три строки в том же порядке.</p>
          </div>
          <div className="field-stack">
            <div className="password-label">
              <Label htmlFor="account-password">Пароль</Label>
              {account?.hasPassword && (
                <button type="button" onClick={() => { setRemovePassword(!removePassword); setPassword(""); }}>
                  {removePassword ? "Оставить прежний" : "Удалить пароль"}
                </button>
              )}
            </div>
            <SecretInput id="account-password" label="пароль" disabled={removePassword}
              placeholder={removePassword ? "Пароль будет удалён" : account?.hasPassword ? "Пароль сохранён" : "Введите пароль"}
              value={password} onChange={(e) => setPassword(e.target.value)} />
          </div>
          <div className="field-stack">
            <Label htmlFor="account-secret">2FA-ключ</Label>
            <SecretInput id="account-secret" label="2FA-ключ" required={!account}
              placeholder={account ? "Ключ сохранён" : "Секретный ключ Base32"}
              value={secret} onChange={(e) => setSecret(e.target.value)} />
          </div>
          {error && <p role="alert" className="form-error">{error}</p>}
          <DialogFooter>
            <Button type="button" variant="outline" disabled={busy} onClick={onClose}>Отмена</Button>
            <Button type="submit" disabled={busy}>{busy && <LoaderCircle className="animate-spin" />}Сохранить</Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
