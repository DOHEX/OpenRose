import { signal } from "nsh";
import { Dialog } from "nsh-miuix";

export interface ConfirmOptions {
  title: string;
  description?: string;
  confirmLabel: string;
  cancelLabel: string;
  destructive?: boolean;
}

interface PendingConfirm {
  options: ConfirmOptions;
  resolve: (ok: boolean) => void;
}

const pending = signal<PendingConfirm | null>(null);

/** A short Miuix confirmation dialog with one result action; resolves true when the user chose it. */
export function confirm(options: ConfirmOptions): Promise<boolean> {
  return new Promise((resolve) => {
    pending()?.resolve(false);
    pending.set({ options, resolve });
  });
}

/** Root host that renders active `confirm()` requests using `nsh-miuix` `Dialog`. */
export function ConfirmHost() {
  let last: ConfirmOptions | null = null;
  const current = () => {
    const p = pending();
    if (p) last = p.options;
    return p?.options ?? last;
  };
  const settle = (ok: boolean) => {
    const p = pending();
    if (!p) return;
    pending.set(null);
    p.resolve(ok);
  };
  return (
    <Dialog
      open={pending() !== null}
      title={current()?.title ?? ""}
      summary={current()?.description}
      cancelText={current()?.cancelLabel ?? ""}
      confirmText={current()?.confirmLabel ?? ""}
      destructive={current()?.destructive === true}
      centerInContent
      testID="confirm-dialog"
      onOpenChange={({ open }) => {
        if (!open) settle(false);
      }}
      onCancel={() => settle(false)}
      onConfirm={() => settle(true)}
    />
  );
}
