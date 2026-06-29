import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { FormEvent, useEffect, useState, useTransition } from "react";

type EngineState = {
  whisper_path: string | null;
  vad_path: string | null;
  downloaded_models: string[];
  installed_version: string | null;
  install_status: string;
  error_message: string | null;
  last_checked_at: string;
};

type Job = {
  id: number;
  input_path: string;
  output_path: string | null;
  intermediate_srt_path: string | null;
  model: string;
  language_code: string;
  language_label: string;
  script: string;
  segment_count: number | null;
  max_words_per_caption: number;
  status: string;
  error_message: string | null;
  started_at: string | null;
  finished_at: string | null;
  created_at: string;
  updated_at: string;
};

type ProgressEvent = {
  phase: string;
  message: string;
  percent: number | null;
};

type TranscriptEvent = {
  segment_index: number;
  start_seconds: number;
  end_seconds: number;
  text: string;
};

type SubtitlePreview = {
  title: string;
  contents: string;
};

const languages = [
  { code: "sr", label: "Serbian" },
  { code: "hr", label: "Croatian" },
  { code: "bs", label: "Bosnian" },
  { code: "en", label: "English" },
  { code: "auto", label: "Auto detect" },
];

const models = [
  "large-v3-turbo-q8_0",
  "large-v3-turbo",
  "large-v3",
  "medium",
  "small",
];

export default function App() {
  const [engine, setEngine] = useState<EngineState | null>(null);
  const [jobs, setJobs] = useState<Job[]>([]);
  const [inputPath, setInputPath] = useState("");
  const [outputDir, setOutputDir] = useState("");
  const [model, setModel] = useState("large-v3-turbo-q8_0");
  const [languageCode, setLanguageCode] = useState("hr");
  const [script, setScript] = useState("latin");
  const [maxWords, setMaxWords] = useState(3);
  const [message, setMessage] = useState(
    "Checking what is ready on this Mac...",
  );
  const [progress, setProgress] = useState<ProgressEvent | null>(null);
  const [transcript, setTranscript] = useState<TranscriptEvent[]>([]);
  const [subtitlePreview, setSubtitlePreview] =
    useState<SubtitlePreview | null>(null);
  const [isPending, startTransition] = useTransition();
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let unlistenProgress: (() => void) | undefined;
    let unlistenTranscript: (() => void) | undefined;
    void listen<ProgressEvent>("saptac://progress", (event) => {
      setProgress(event.payload);
      setMessage(event.payload.message);
    }).then((cleanup) => {
      unlistenProgress = cleanup;
    });
    void listen<TranscriptEvent>("saptac://transcript", (event) => {
      setTranscript((current) => mergeTranscriptEvent(current, event.payload));
    }).then((cleanup) => {
      unlistenTranscript = cleanup;
    });
    void refresh();

    return () => {
      unlistenProgress?.();
      unlistenTranscript?.();
    };
  }, []);

  async function refresh() {
    const [engineState, history] = await Promise.all([
      invoke<EngineState>("check_engine"),
      invoke<Job[]>("list_jobs"),
    ]);
    setEngine(engineState);
    setJobs(history);
    setMessage(
      engineState.install_status === "ready"
        ? "Ready to go."
        : "Download a model to get started.",
    );
  }

  async function installEngine() {
    setBusy(true);
    const modelLabel = friendlyModelName(model);
    setProgress({
      phase: "download",
      message: `Downloading ${modelLabel}...`,
      percent: 0,
    });
    setMessage(`${modelLabel} is downloading. This can take a few minutes.`);
    try {
      const engineState = await invoke<EngineState>("install_engine", {
        modelName: model,
      });
      setEngine(engineState);
      setProgress({
        phase: "download",
        message: `${modelLabel} is ready to use.`,
        percent: 100,
      });
      setMessage(`${modelLabel} is ready to use.`);
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function chooseInput() {
    const selected = await open({
      multiple: false,
      directory: false,
      filters: [
        {
          name: "Media",
          extensions: ["mp4", "mov", "m4v", "mp3", "m4a", "wav", "aac", "flac"],
        },
      ],
    });
    if (typeof selected === "string") {
      setInputPath(selected);
      if (!outputDir) {
        setOutputDir(selected.slice(0, selected.lastIndexOf("/")));
      }
    }
  }

  async function chooseOutputDir() {
    const selected = await open({ multiple: false, directory: true });
    if (typeof selected === "string") {
      setOutputDir(selected);
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    const language =
      languages.find((item) => item.code === languageCode) ?? languages[0];
    setBusy(true);
    setTranscript([]);
    setProgress({
      phase: "preparing",
      message: "Getting everything ready...",
      percent: 0,
    });
    setMessage("Getting your file ready...");
    try {
      const job = await invoke<Job>("start_transcode", {
        options: {
          input_path: inputPath,
          output_dir: outputDir,
          model,
          language_code: language.code,
          language_label: language.label,
          script,
          max_words_per_caption: maxWords,
        },
      });
      if (job.output_path) {
        await revealPath(job.output_path);
      }
      setMessage(
        `Subtitles are ready: ${job.output_path ?? "Saved successfully."}`,
      );
      startTransition(() => {
        void refresh();
      });
    } catch (error) {
      setProgress(null);
      setMessage(String(error));
      startTransition(() => {
        void refresh();
      });
    } finally {
      setBusy(false);
    }
  }

  async function openPath(path: string) {
    await invoke("open_path", { path });
  }

  async function previewSubtitle(path: string) {
    const contents = await invoke<string>("read_subtitle_file", { path });
    setSubtitlePreview({ title: fileName(path), contents });
  }

  async function revealPath(path: string) {
    await invoke("reveal_path", { path });
  }

  const modelReady = engine?.downloaded_models.includes(model) ?? false;
  const engineReady = engine?.install_status === "ready" && modelReady;
  const primaryActionLabel = modelReady
    ? busy
      ? "Working..."
      : "Create subtitles"
    : busy
      ? "Downloading..."
      : `Download ${friendlyModelName(model)}`;

  async function handlePrimaryAction() {
    if (modelReady) {
      const fakeEvent = { preventDefault() {} } as FormEvent;
      await submit(fakeEvent);
      return;
    }
    await installEngine();
  }

  return (
    <main className="shell">
      <header className="topbar">
        <div>
          <h1>Saptac</h1>
          <p className="eyebrow">vtpnncs cici!</p>
        </div>
        <p className={`inline-status ${modelReady ? "ready" : "missing"}`}>
          {modelReady
            ? `${friendlyModelName(model)} is ready`
            : `${friendlyModelName(model)} still needs a one-time download`}
        </p>
      </header>

      <form className="card task-panel" onSubmit={submit}>
        <div className="task-grid">
          <div className="primary-stack">
            <div className="field task-file">
              <label>Choose a video or audio file</label>
              <div className="picker-row">
                <input
                  readOnly
                  value={inputPath}
                  placeholder="Select an MP4, MOV, MP3, WAV..."
                />
                <button type="button" onClick={chooseInput}>
                  Select file
                </button>
              </div>
            </div>

            <div className="field task-output">
              <label>Save subtitles here</label>
              <div className="picker-row">
                <input
                  readOnly
                  value={outputDir}
                  placeholder="Choose the output folder"
                />
                <button type="button" onClick={chooseOutputDir}>
                  Select folder
                </button>
              </div>
            </div>
          </div>

          <aside className="run-panel">
            <div className="field task-model">
              <label>Speech model</label>
              <select
                value={model}
                onChange={(event) => setModel(event.target.value)}
              >
                {models.map((item) => (
                  <option key={item} value={item}>
                    {friendlyModelName(item)}
                    {engine?.downloaded_models.includes(item)
                      ? " · downloaded"
                      : ""}
                  </option>
                ))}
              </select>
            </div>

            <div className={`model-state ${modelReady ? "ready" : "missing"}`}>
              <span>{friendlyModelName(model)}</span>
              <p>
                {modelReady
                  ? "Ready to use on this Mac."
                  : "Download it once, then it stays available on this Mac."}
              </p>
            </div>

            <div className="field task-action">
              <label>Action</label>
              <button
                className="primary action-button"
                type={modelReady ? "submit" : "button"}
                disabled={busy || (modelReady && (!inputPath || !outputDir))}
                onClick={
                  modelReady ? undefined : () => void handlePrimaryAction()
                }
              >
                {primaryActionLabel}
              </button>
              <small className="field-note">
                {modelReady
                  ? "Once your file is selected, create the subtitles."
                  : "Download this model first, then you can create subtitles."}
              </small>
            </div>
          </aside>
        </div>

        <div className="message inline-message" aria-live="polite">
          {isPending ? "Refreshing history..." : message}
          {progress ? <ProgressBar progress={progress} /> : null}
        </div>

        <details className="advanced">
          <summary>More options</summary>
          <div className="advanced-grid">
            <div className="field">
              <label>Language</label>
              <select
                value={languageCode}
                onChange={(event) => setLanguageCode(event.target.value)}
              >
                {languages.map((item) => (
                  <option key={item.code} value={item.code}>
                    {item.label}
                  </option>
                ))}
              </select>
            </div>

            <div className="field">
              <label>Writing system</label>
              <select
                value={script}
                onChange={(event) => setScript(event.target.value)}
              >
                <option value="latin">Latin</option>
                <option value="auto">Keep original</option>
              </select>
            </div>

            <div className="field">
              <label>Words in each subtitle line</label>
              <input
                type="number"
                min={1}
                max={8}
                value={maxWords}
                onChange={(event) => setMaxWords(Number(event.target.value))}
              />
            </div>
          </div>
        </details>
      </form>

      {busy && transcript.length > 0 ? (
        <section className="transcript">
          <div className="section-heading">
            <h2>Live transcript</h2>
            <span>{transcript.length} latest lines</span>
          </div>
          <div className="transcript-list">
            {transcript.map((segment, index) => (
              <div
                className="transcript-row"
                key={`${segment.start_seconds}-${index}`}
              >
                <time>{formatTime(segment.start_seconds)}</time>
                <p>{segment.text}</p>
              </div>
            ))}
          </div>
        </section>
      ) : null}

      {subtitlePreview ? (
        <section className="preview-panel">
          <div className="section-heading">
            <h2>{subtitlePreview.title}</h2>
            <button type="button" onClick={() => setSubtitlePreview(null)}>
              Close
            </button>
          </div>
          <pre className="subtitle-preview">{subtitlePreview.contents}</pre>
        </section>
      ) : null}

      <details className="history-panel" open>
        <summary>Previous subtitle jobs</summary>
        <div className="history-header">
          <span>
            {jobs.length === 0
              ? "Nothing here yet."
              : `${jobs.length} saved job${jobs.length === 1 ? "" : "s"}`}
          </span>
          <button type="button" onClick={() => void refresh()}>
            Refresh
          </button>
        </div>
        {jobs.length === 0 ? (
          <p className="empty">After you run a file, it will show up here.</p>
        ) : null}
        <div className="jobs-list">
          {jobs.map((job) => (
            <article className="job" key={job.id}>
              <div>
                <strong>{fileName(job.input_path)}</strong>
                <p>
                  {job.language_label} / {friendlyModelName(job.model)} /{" "}
                  {job.segment_count ?? 0} subtitle lines
                </p>
                {job.error_message ? (
                  <p className="error">{job.error_message}</p>
                ) : null}
              </div>
              <span className={`pill ${job.status}`}>{job.status}</span>
              <div className="job-actions">
                {job.output_path ? (
                  <button
                    type="button"
                    className="job-action-primary"
                    onClick={() => void previewSubtitle(job.output_path!)}
                  >
                    Preview
                  </button>
                ) : null}
                {job.output_path ? (
                  <button
                    type="button"
                    className="job-action-secondary"
                    onClick={() => void revealPath(job.output_path!)}
                  >
                    Reveal
                  </button>
                ) : null}
              </div>
            </article>
          ))}
        </div>
      </details>
    </main>
  );
}

function fileName(path: string) {
  return path.split("/").pop() || path;
}

function friendlyModelName(model: string) {
  return model
    .replace("large-v3-turbo-q8_0", "Large v3 Turbo Q8")
    .replace("large-v3-turbo", "Large v3 Turbo")
    .replace("large-v3", "Large v3")
    .replace("medium", "Medium")
    .replace("small", "Small");
}

function formatTime(seconds: number) {
  const safeSeconds = Math.max(0, Math.floor(seconds));
  const minutes = Math.floor(safeSeconds / 60);
  const remainingSeconds = safeSeconds % 60;
  return `${minutes}:${remainingSeconds.toString().padStart(2, "0")}`;
}

function mergeTranscriptEvent(
  current: TranscriptEvent[],
  next: TranscriptEvent,
) {
  const normalizedText = next.text.trim();
  const nextEvent = { ...next, text: normalizedText };
  const existingIndex = current.findIndex(
    (item) => item.segment_index === next.segment_index,
  );

  if (existingIndex >= 0) {
    const updated = [...current];
    updated[existingIndex] = nextEvent;
    return updated.slice(-30);
  }

  return [...current, nextEvent].slice(-30);
}

function ProgressBar({ progress }: { progress: ProgressEvent }) {
  const hasPercent = typeof progress.percent === "number";
  return (
    <div className="progress-block">
      <div className="progress-meta">
        <span>{progressLabel(progress.phase)}</span>
        <span>
          {hasPercent ? `${Math.round(progress.percent ?? 0)}%` : "Working"}
        </span>
      </div>
      <div className={`progress-track ${hasPercent ? "" : "indeterminate"}`}>
        <div
          className="progress-fill"
          style={hasPercent ? { width: `${progress.percent}%` } : undefined}
        />
      </div>
    </div>
  );
}

function progressLabel(phase: string) {
  switch (phase) {
    case "download":
      return "Downloading model";
    case "preparing":
    case "prepare":
      return "Preparing audio";
    case "transcribe":
      return "Listening and transcribing";
    case "split":
      return "Building subtitle file";
    case "done":
      return "Finished";
    default:
      return "Working";
  }
}
