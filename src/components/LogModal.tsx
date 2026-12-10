import { useEffect, useId, useRef, useState } from "react";
import { Check, Copy } from "lucide-react";
import { useI18n } from "../lib/i18n";

interface LogModalProps {
  open: boolean;
  title: string;
  subtitle?: string;
  logText: string;
  onClose: () => void;
}

export function LogModal({
  open,
  title,
  subtitle,
  logText,
  onClose,
}: LogModalProps) {
  const { pick } = useI18n();
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;

    if (open && !dialog.open) {
      setCopied(false);
      dialog.returnValue = "";
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  async function handleCopy() {
    try {
      await navigator.clipboard.writeText(logText);
      setCopied(true);
    } catch {
      setCopied(false);
    }
  }

  function handleClose() {
    const dialog = dialogRef.current;
    if (dialog) {
      dialog.returnValue = "";
    }
    onClose();
  }

  return (
    <dialog ref={dialogRef} aria-labelledby={titleId} onClose={handleClose}>
      <div className="p-4">
        <div className="flex items-start justify-between gap-3">
          <div>
            <h1 id={titleId} className="text-sm font-semibold">
              {title}
            </h1>
            {subtitle && (
              <p
                className="mt-0.5 text-[11px]"
                style={{ color: "var(--mp-text-muted)" }}
              >
                {subtitle}
              </p>
            )}
          </div>
          <button type="button" onClick={handleCopy} className="mp-btn">
            {copied ? (
              <>
                <Check className="h-3.5 w-3.5" />
                {pick("Kopiert", "Copied")}
              </>
            ) : (
              <>
                <Copy className="h-3.5 w-3.5" />
                {pick("Kopieren", "Copy")}
              </>
            )}
          </button>
        </div>

        <pre
          className="mt-3 max-h-72 overflow-auto rounded border p-3 font-mono text-[11px] whitespace-pre-wrap break-words"
          style={{
            backgroundColor: "var(--mp-surface-subtle)",
            borderColor: "var(--mp-border)",
            color: "var(--mp-text)",
          }}
        >
          {logText}
        </pre>

        <form method="dialog" className="mt-3 flex justify-end">
          <button type="submit" value="close" autoFocus className="mp-btn">
            {pick("Schließen", "Close")}
          </button>
        </form>
      </div>
    </dialog>
  );
}
