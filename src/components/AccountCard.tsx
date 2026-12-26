import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { Check, Copy, ExternalLink, Files, KeyRound, Pencil, Trash2 } from "lucide-react";
import type { Account } from "@/components/AccountDialog";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Progress } from "@/components/ui/progress";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";

export type Code = { id: string; code: string; remaining: number };
type CopyField = "login" | "password" | "secret" | "bundle" | "code";

type AccountCardProps = {
  account: Account;
  code?: Code;
  onEdit: () => void;
  onDelete: () => void;
};

export function AccountCard({ account, code, onEdit, onDelete }: AccountCardProps) {
  const [copied, setCopied] = useState<CopyField | null>(null);
  const [error, setError] = useState("");
  const reset = useRef<number | undefined>(undefined);
  const keyOnly = !account.login && !account.hasPassword;
  useEffect(() => () => window.clearTimeout(reset.current), []);

  async function copy(field: CopyField) {
    setError("");
    try {
      if (field === "code") {
        if (!code) return;
        await writeText(code.code);
      } else {
        await invoke("copy_credentials", { id: account.id, field });
      }
      window.clearTimeout(reset.current);
      setCopied(field);
      reset.current = window.setTimeout(() => setCopied(null), 1500);
    } catch {
      setError("Не удалось скопировать данные. Попробуйте ещё раз.");
    }
  }

  async function openWebsite() {
    setError("");
    try {
      await invoke("open_website", { id: account.id });
    } catch (reason) {
      setError(String(reason));
    }
  }

  function copyButton(field: Exclude<CopyField, "code">, label: string, description: string) {
    const done = copied === field;
    const Icon = done ? Check : field === "bundle" ? Files : Copy;
    return (
      <Tooltip>
        <TooltipTrigger asChild>
          <Button
            variant="outline" size="sm"
            className={field === "bundle" ? "copy-bundle" : undefined}
            data-copied={done} aria-label={`${description} · ${account.name}`}
            onClick={() => void copy(field)}
          >
            <Icon />{label}
          </Button>
        </TooltipTrigger>
        <TooltipContent>{done ? "Скопировано" : description}</TooltipContent>
      </Tooltip>
    );
  }

  const credentials = (
    <div className="credential-actions">
      {account.login && copyButton("login", "Логин", "Скопировать логин")}
      {account.hasPassword && copyButton("password", "Пароль", "Скопировать пароль")}
      {copyButton("secret", "2FA-ключ", "Скопировать 2FA-ключ")}
      {account.login && account.hasPassword && copyButton("bundle", "Вся связка", "Скопировать логин, пароль и 2FA-ключ в три строки")}
    </div>
  );

  return (
    <Card className="account-card">
      <div className="account-top">
        <div className="account-symbol"><KeyRound size={18} /></div>
        <div className="account-main">
          <div className="account-title">
            <h3 className="account-name" title={account.name}>{account.name}</h3>
            {account.website && (
              <button className="website" onClick={() => void openWebsite()} title={account.website}
                aria-label={`Открыть ${account.website} в браузере`}>
                <span>{account.website.replace(/^https?:\/\//, "").replace(/\/$/, "")}</span><ExternalLink size={12} />
              </button>
            )}
          </div>
          {account.login && <div className="account-caption" title={account.login}>{account.login}</div>}
        </div>
        {keyOnly && credentials}
        <Tooltip>
          <TooltipTrigger asChild>
            <button className="code-area" disabled={!code} data-copied={copied === "code"}
              aria-label={`Скопировать код ${account.name}`} onClick={() => void copy("code")}>
              <span className="code-value">{code?.code.match(/.{1,3}/g)?.join(" ") ?? "••• •••"}</span>
              {copied === "code" ? <Check size={16} /> : <Copy size={16} />}
              <Progress value={code ? ((30 - code.remaining) / 30) * 100 : 0} className="code-progress" />
              <span className="countdown">{code?.remaining ?? 30} сек.</span>
            </button>
          </TooltipTrigger>
          <TooltipContent>{copied === "code" ? "Скопировано" : "Скопировать код"}</TooltipContent>
        </Tooltip>
        <div className="row-actions">
          <Tooltip>
            <TooltipTrigger asChild>
              <Button variant="ghost" size="icon" aria-label={`Изменить аккаунт ${account.name}`} onClick={onEdit}><Pencil /></Button>
            </TooltipTrigger>
            <TooltipContent>Изменить аккаунт</TooltipContent>
          </Tooltip>
          <Dialog>
            <Tooltip>
              <TooltipTrigger asChild>
                <DialogTrigger asChild>
                  <Button variant="ghost" size="icon" aria-label={`Удалить аккаунт ${account.name}`}><Trash2 /></Button>
                </DialogTrigger>
              </TooltipTrigger>
              <TooltipContent>Удалить аккаунт</TooltipContent>
            </Tooltip>
            <DialogContent>
              <DialogHeader>
                <DialogTitle>Удалить аккаунт?</DialogTitle>
                <DialogDescription className="wrap-anywhere">Все данные аккаунта «{account.name}», включая 2FA-ключ, будут удалены с этого компьютера.</DialogDescription>
              </DialogHeader>
              <DialogFooter>
                <DialogClose asChild><Button variant="outline">Отмена</Button></DialogClose>
                <DialogClose asChild><Button variant="destructive" onClick={onDelete}>Удалить</Button></DialogClose>
              </DialogFooter>
            </DialogContent>
          </Dialog>
        </div>
      </div>
      {!keyOnly && credentials}
      {error && <p className="form-error" role="alert">{error}</p>}
    </Card>
  );
}
