import { useEffect, useId, useRef } from "react";
import { useI18n } from "../lib/i18n";

interface ConfirmDialogProps {
  open: boolean;
  title: string;
  description: string;
  confirmLabel: string;
  cancelLabel?: string;
  destructive?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

export function ConfirmDialog({
  open,
  title,
  description,
  confirmLabel,
  cancelLabel,
  destructive = false,
  onConfirm,
  onCancel,
}: ConfirmDialogProps) {
  const { pick } = useI18n();
  const dialogRef = useRef<HTMLDialogElement>(null);
  const resolvedCancelLabel = cancelLabel ?? pick("Abbrechen", "Cancel");
  const titleId = useId();

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;

    if (open && !dialog.open) {
      dialog.returnValue = "";
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  function handleClose() {
    const dialog = dialogRef.current;
    if (!dialog) return;
    const choice = dialog.returnValue;
    dialog.returnValue = "";
    if (choice === "confirm") {
      onConfirm();
    } else {
      onCancel();
    }
  }

  return (
    <dialog ref={dialogRef} aria-labelledby={titleId} onClose={handleClose}>
      <div className="p-4">
        <h1 id={titleId} className="text-sm font-semibold">
          {title}
        </h1>
        <p
          className="mt-2 text-xs leading-relaxed"
          style={{ color: "var(--mp-text-muted)" }}
        >
          {description}
        </p>
        <form method="dialog" className="mt-4 flex justify-end gap-2">
          <button type="submit" value="cancel" autoFocus className="mp-btn">
            {resolvedCancelLabel}
          </button>
          <button
            type="submit"
            value="confirm"
            className={destructive ? "mp-btn-danger" : "mp-btn-primary"}
          >
            {confirmLabel}
          </button>
        </form>
      </div>
    </dialog>
  );
}
