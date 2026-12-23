import { create } from 'zustand';
import { api } from '../bridge/api';
import { isCancellation, toAppError, type AppError } from '../bridge/errors';
import type { InstallerCacheInfo, MacOsVersion, RecoveryProgress, TaskUpdate } from '../bridge/types';
import { TASK_KINDS, useTasks } from './tasks';
import { useWizard } from './wizard';

/** The full macOS installer for installing without internet. */
interface InstallerState {
  info: InstallerCacheInfo | null;
  infoFor: MacOsVersion | null;
  infoError: AppError | null;
  /** Release that is being downloaded. */
  downloading: MacOsVersion | null;
  taskId: string | null;
  progress: RecoveryProgress | null;
  error: AppError | null;
  errorFor: MacOsVersion | null;

  load: (version: MacOsVersion) => Promise<void>;
  download: (version: MacOsVersion) => Promise<void>;
  cancel: () => Promise<void>;
  onProgress: (progress: RecoveryProgress) => void;
  onTask: (update: TaskUpdate) => void;
  reset: () => void;
}

const initial = {
  info: null,
  infoFor: null,
  infoError: null,
  downloading: null,
  taskId: null,
  progress: null,
  error: null,
  errorFor: null,
};

let sequence = 0;

export const useInstaller = create<InstallerState>((set, get) => ({
  ...initial,

  load: async (version) => {
    const ticket = ++sequence;
    set({ infoFor: version, info: null, infoError: null });
    try {
      const info = await api.getCachedInstallerInfo(version);
      if (ticket === sequence) set({ info });
    } catch (err) {
      if (ticket === sequence) set({ infoError: toAppError(err) });
    }
  },

  download: async (version) => {
    if (get().downloading) return;
    set({ downloading: version, taskId: null, progress: null, error: null, errorFor: null });
    useWizard.getState().lock('recovery');
    try {
      const info = await api.downloadInstaller(version);
      sequence += 1;
      set({ info, infoFor: version, infoError: null, downloading: null });
    } catch (err) {
      const error = toAppError(err);
      set({ downloading: null, ...(isCancellation(error) ? {} : { error, errorFor: version }) });
    } finally {
      useWizard.getState().unlock('recovery');
    }
  },

  cancel: async () => {
    if (!get().downloading) return;
    const taskId = get().taskId ?? useTasks.getState().running(TASK_KINDS.installer)?.taskId ?? null;
    if (taskId) await useTasks.getState().cancel(taskId);
  },

  onProgress: (progress) => {
    if (progress.version === get().downloading) set({ progress, taskId: progress.taskId });
  },

  onTask: (update) => {
    const state = get();
    if (update.kind === TASK_KINDS.installer && state.downloading && !state.taskId) set({ taskId: update.taskId });
  },

  reset: () => {
    if (get().downloading) return;
    sequence += 1;
    set(initial);
  },
}));
