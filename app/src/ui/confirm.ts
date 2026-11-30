import { AlertDialog } from "nsh/base";

/** A short confirmation with one result action; resolves true when the user chose it. For consequential actions only. */
export async function confirm(options: {
  title: string;
  description?: string;
  confirmLabel: string;
  cancelLabel: string;
}): Promise<boolean> {
  const { action } = await AlertDialog.show({
    title: options.title,
    description: options.description,
    actions: [
      { id: "cancel", label: options.cancelLabel, role: "cancel" },
      { id: "confirm", label: options.confirmLabel },
    ],
  });
  return action === "confirm";
}
