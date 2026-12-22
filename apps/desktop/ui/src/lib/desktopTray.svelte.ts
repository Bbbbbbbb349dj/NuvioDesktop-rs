import { desktopTraySetCloseToTray, desktopTraySetLabels, type DesktopTrayState } from "./api";

/** `DesktopTraySettings`. The shell owns the value; it turns it off if the icon cannot be shown. */
export const desktopTray = $state<DesktopTrayState>({ supported: false, closeToTray: false });

function apply(state: DesktopTrayState): void {
  desktopTray.supported = state.supported;
  desktopTray.closeToTray = state.closeToTray;
}

/** The icon's menu texts. The shell adds the icon with the first ones it receives. */
export async function syncDesktopTrayLabels(open: string, quit: string): Promise<void> {
  try {
    apply(await desktopTraySetLabels(open, quit));
  } catch (failure) {
    console.warn("system tray labels failed", failure);
  }
}

export async function setCloseToTray(enabled: boolean): Promise<void> {
  try {
    apply(await desktopTraySetCloseToTray(enabled));
  } catch (failure) {
    console.warn("close to tray preference failed", failure);
  }
}
