import {
  controllerSoundPlay,
  controllerSoundSetEnabled,
  controllerSoundState,
  type ControllerSoundState,
} from "./api";

/** `ControllerSoundSettings` (`ControllerSoundPlayer.kt`). Defaults to enabled. */
export const controllerSound = $state<ControllerSoundState & { loaded: boolean }>({
  supported: true,
  enabled: true,
  loaded: false,
});

export async function ensureControllerSoundLoaded() {
  if (controllerSound.loaded) return;
  controllerSound.loaded = true;
  try {
    const state = await controllerSoundState();
    controllerSound.supported = state.supported;
    controllerSound.enabled = state.enabled;
  } catch (failure) {
    console.warn("controller sound state failed", failure);
  }
}

export async function setControllerSoundEnabled(enabled: boolean) {
  try {
    const state = await controllerSoundSetEnabled(enabled);
    controllerSound.supported = state.supported;
    controllerSound.enabled = state.enabled;
  } catch (failure) {
    console.warn("controller sound preference failed", failure);
  }
}

let soundQueue: Promise<unknown> = Promise.resolve();

function play(kind: "navigate" | "select" | "back") {
  soundQueue = soundQueue.then(() => invokeSound(kind)).catch(() => undefined);
}

function invokeSound(kind: "navigate" | "select" | "back") {
  if (!controllerSound.enabled) return;
  void controllerSoundPlay(kind).catch((failure) =>
    console.debug("controller sound playback failed", failure),
  );
}

/** `ControllerSoundPlayer.playNavigate` (60 ms debounce lives in the shell). */
export function playControllerNavigate() {
  play("navigate");
}

export function playControllerSelect() {
  play("select");
}

export function playControllerBack() {
  play("back");
}
