// SPDX-License-Identifier: GPL-3.0-only
import { Dialog } from "../ui/dialog-kit";
import { closeDialog, dialogOpen, windowId, type DialogName } from "./state";

/** The window of one menu dialog; it exists while the dialog is open. */
export function MenuDialog(props: { name: DialogName; title: () => string; width: number; height: number; body: () => any }) {
  const Body = props.body;
  return (
    <>
      {dialogOpen(props.name) ? (
        <Dialog id={windowId(props.name)} title={props.title()} width={props.width} height={props.height} onClose={() => closeDialog(props.name)}>
          <Body />
        </Dialog>
      ) : null}
    </>
  );
}
