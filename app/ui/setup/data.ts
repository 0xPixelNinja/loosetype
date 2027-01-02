import { useState } from "react";
import { type Api, useLoaded } from "../api";
import type {
  Error as AppError,
  AppInfo,
  Device,
  PackView,
  PermissionStatus,
  Platform,
  Settings,
} from "../generated/bindings";

export type Ready = {
  settings: Settings;
  platform: Platform;
  info: AppInfo;
  packs: PackView[];
  permissions: PermissionStatus[];
  microphones: Device[];
};

const loadSettings = (api: Api) => api.settings();
const loadInfo = (api: Api) => api.appInfo();
const loadPacks = (api: Api) => api.packs();
const loadPermissions = (api: Api) => api.permissions();
const loadMicrophones = (api: Api) => api.microphones();

/** Everything the steps look at, kept up to date by events. */
export function useSetupData() {
  const settings = useLoaded(loadSettings, ["settings"]);
  const info = useLoaded(loadInfo);
  const packs = useLoaded(loadPacks, ["pack", "settings"]);
  const permissions = useLoaded(loadPermissions, ["permissions_changed"]);
  const microphones = useLoaded(loadMicrophones, ["microphones_changed", "permissions_changed"]);
  const all = [settings, info, packs, permissions, microphones];
  const ready: Ready | undefined =
    settings.data && info.data && packs.data && permissions.data && microphones.data
      ? {
          settings: settings.data,
          platform: info.data.platform,
          info: info.data,
          packs: packs.data,
          permissions: permissions.data,
          microphones: microphones.data,
        }
      : undefined;
  return {
    ready,
    hasFailed: all.some(({ error }) => error),
    retry: () => {
      for (const { reload } of all) void reload();
    },
  };
}

type Answer = { status: "ok" } | { status: "error"; error: AppError };

/** Sends a command, and remembers that it did not work. */
export function useCommands() {
  const [hasFailed, setFailed] = useState(false);
  return {
    hasFailed,
    forget: () => setFailed(false),
    run: async (command: Promise<Answer>) => {
      const { status } = await command;
      setFailed(status === "error");
      return status === "ok";
    },
  };
}

export type Run = ReturnType<typeof useCommands>["run"];
