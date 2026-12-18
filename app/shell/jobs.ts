import { signal } from "nsh";
import { modules } from "./modules";
import type { LocalizedText } from "./types";

export type JobState = "running" | "done" | "cancelled" | "failed";

export interface JobInfo {
  id: string;
  moduleId: string;
  title: string;
  state: JobState;
  progress: number | null;
  message: string | null;
}

export interface JobContext {
  id: string;
  signal: AbortSignal;
  progress: (value: number) => void;
  report: (message: string) => void;
}

export interface JobOptions {
  title: LocalizedText;
  run: (context: JobContext) => void | Promise<void>;
}

export interface JobHandle {
  id: string;
  cancel: () => void;
  done: Promise<void>;
}

interface StoredJob {
  info: JobInfo;
  title: LocalizedText;
  controller: AbortController;
  promise: Promise<void>;
}

const jobsMap = new Map<string, StoredJob>();
const version = signal(0);
let nextId = 1;

function bump() {
  version.set(version() + 1);
}

function cancelJob(id: string) {
  const job = jobsMap.get(id);
  if (!job || job.info.state !== "running") return;
  job.controller.abort();
  job.info = { ...job.info, state: "cancelled" };
  bump();
}

export function startJob(moduleId: string, options: JobOptions): JobHandle {
  const id = `job-${nextId++}`;
  const controller = new AbortController();
  const titleText = typeof options.title === "function" ? options.title() : options.title;
  const job: StoredJob = {
    info: {
      id,
      moduleId,
      title: titleText,
      state: "running",
      progress: null,
      message: null,
    },
    title: options.title,
    controller,
    promise: Promise.resolve(),
  };
  jobsMap.set(id, job);
  bump();
  const context: JobContext = {
    id,
    signal: controller.signal,
    progress: (value: number) => {
      if (job.info.state !== "running") return;
      job.info = { ...job.info, progress: Math.max(0, Math.min(100, value)) };
      bump();
    },
    report: (message: string) => {
      if (job.info.state !== "running") return;
      job.info = { ...job.info, message };
      bump();
    },
  };
  let result: void | Promise<void>;
  try {
    result = options.run(context);
  } catch (error) {
    if (controller.signal.aborted) {
      job.info = { ...job.info, state: "cancelled" };
    } else {
      job.info = { ...job.info, state: "failed", message: String(error) };
    }
    bump();
    result = undefined;
  }
  job.promise = Promise.resolve(result).then(
    () => {
      if (job.info.state === "running") {
        job.info = { ...job.info, state: "done", progress: 100 };
        bump();
      }
    },
    (error) => {
      if (controller.signal.aborted) {
        if (job.info.state !== "cancelled") {
          job.info = { ...job.info, state: "cancelled" };
          bump();
        }
      } else {
        job.info = { ...job.info, state: "failed", message: String(error) };
        bump();
      }
    },
  );
  return { id, cancel: () => cancelJob(id), done: job.promise };
}

export function cancelModuleJobs(moduleId: string): void {
  for (const [id, job] of Array.from(jobsMap.entries())) {
    if (job.info.moduleId !== moduleId) continue;
    cancelJob(id);
    jobsMap.delete(id);
  }
  bump();
}

modules.onDisabled((id) => cancelModuleJobs(id));

export function jobList(): JobInfo[] {
  version();
  return Array.from(jobsMap.values()).map((job) => {
    const title = typeof job.title === "function" ? job.title() : job.title;
    return { ...job.info, title };
  });
}

export const jobs = {
  start: startJob,
  cancel: cancelJob,
  cancelModule: cancelModuleJobs,
  list: jobList,
};
