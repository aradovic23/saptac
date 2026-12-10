import { setWindowGlass } from "@sosweetham/tauri-plugin-system-components-api";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { FormEvent, useEffect, useState } from "react";
import { SystemButton, SystemProgress } from "./system-controls";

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

const mediaExtensions = ["mp4", "mov", "m4v", "mp3", "m4a", "wav", "aac", "flac"];

export default function App() {
  const [engine, setEngine] = useState<EngineState | null>(null);
  const [jobs, setJobs] = useState<Job[]>([]);
  const [inputPath, setInputPath] = useState("");
  const [customOutputDir, setCustomOutputDir] = useState("");
  const [model, setModel] = useState("large-v3-turbo-q8_0");
  const [languageCode, setLanguageCode] = useState("sr");
  const [script, setScript] = useState("latin");
  const [maxWords, setMaxWords] = useState(3);
  const [message, setMessage] = useState("");
  const [progress, setProgress] = useState<ProgressEvent | null>(null);
  const [transcript, setTranscript] = useState<TranscriptEvent[]>([]);
  const [result, setResult] = useState<{ jobId: number; path: string } | null>(null);
  const [subtitlePreview, setSubtitlePreview] =
    useState<SubtitlePreview | null>(null);
  const [busy, setBusy] = useState(false);
  const [dropActive, setDropActive] = useState(false);
  const inputDir = inputPath ? inputPath.slice(0, inputPath.lastIndexOf("/")) || "/" : "";
  const outputDir = customOutputDir || inputDir;
  const modelReady = engine?.downloaded_models.includes(model) ?? false;
  const language = languages.find((item) => item.code === languageCode) ?? languages[0];

  useEffect(() => {
    if (isTauri()) {
      void setWindowGlass({ cornerRadius: 0 })
        .then(() => document.documentElement.classList.add("window-glass"))
        .catch((error) => console.error("Could not enable window glass", error));
    }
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
    void invoke<EngineState>("check_engine")
      .then(setEngine)
      .catch((error) => setMessage(String(error)));
    void refreshJobs();

    return () => {
      unlistenProgress?.();
      unlistenTranscript?.();
    };
  }, []);

  useEffect(() => {
    if (busy) return;
    let active = true;
    const unlisten = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (!active || payload.type === "over") return;
      if (payload.type === "leave") {
        setDropActive(false);
        return;
      }

      const [path] = payload.paths;
      const supported = payload.paths.length === 1 &&
        mediaExtensions.includes(path.split(".").pop()?.toLowerCase() ?? "");
      if (payload.type === "enter") {
        setDropActive(supported);
      } else {
        setDropActive(false);
        if (supported) {
          selectInput(path);
        } else {
          setMessage("Drop one supported video or audio file at a time.");
          setProgress(null);
        }
      }
    });
    void unlisten.catch((error) => console.error("Could not enable file drops", error));
    return () => {
      active = false;
      void unlisten.then((cleanup) => cleanup(), () => {});
    };
  }, [busy]);

  function selectInput(path: string) {
    setInputPath(path);
    setResult(null);
    setMessage("");
    setProgress(null);
  }

  async function refreshJobs() {
    try {
      setJobs(await invoke<Job[]>("list_jobs"));
    } catch (error) {
      console.error("Could not load previous subtitle jobs", error);
    }
  }

  async function chooseInput() {
    try {
      const selected = await open({
        multiple: false,
        directory: false,
        filters: [{ name: "Media", extensions: mediaExtensions }],
      });
      if (typeof selected === "string") {
        selectInput(selected);
      }
    } catch (error) {
      setMessage(String(error));
    }
  }

  async function chooseOutputDir() {
    const selected = await open({ multiple: false, directory: true });
    if (typeof selected === "string") {
      setCustomOutputDir(selected);
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (busy || !inputPath || !outputDir) return;

    setBusy(true);
    setDropActive(false);
    setResult(null);
    setTranscript([]);
    setProgress(null);
    try {
      if (!modelReady) {
        setMessage("Downloading the speech model for this Mac...");
        setEngine(await invoke<EngineState>("install_engine", { modelName: model }));
      }
      setProgress(null);
      setMessage("Getting your file ready...");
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
        setResult({ jobId: job.id, path: job.output_path });
        setMessage("");
        setProgress(null);
      }
    } catch (error) {
      setProgress(null);
      setMessage(String(error));
    } finally {
      await refreshJobs();
      setBusy(false);
    }
  }

  async function previewSubtitle(path: string) {
    try {
      const contents = await invoke<string>("read_subtitle_file", { path });
      setSubtitlePreview({ title: fileName(path), contents });
    } catch (error) {
      setMessage(String(error));
    }
  }

  async function revealPath(path: string) {
    try {
      await invoke("reveal_path", { path });
    } catch (error) {
      setMessage(String(error));
    }
  }

  async function dragSubtitle(jobId: number) {
    try {
      await invoke("drag_subtitle", { jobId });
    } catch {
      setMessage("Couldn’t start the drag. Use Show in Finder to locate the SRT.");
    }
  }

  return (
    <main className="shell">
      <header className="topbar">
        <h1>Saptac</h1>
        <p className="dedication">vtpnncs cici!</p>
      </header>

      <form className="task-panel" onSubmit={submit}>
        {inputPath ? (
          <div className={`source-row${dropActive ? " drop-active" : ""}`}>
            <FileIcon />
            <p className="file-name" title={inputPath}>{fileName(inputPath)}</p>
            <SystemButton type="button" onClick={chooseInput} disabled={busy}>
              Change file
            </SystemButton>
          </div>
        ) : (
          <div className={`drop-zone${dropActive ? " drop-active" : ""}`}>
            <FileIcon />
            <h2>{dropActive ? "Drop to select" : "Drop a video or audio file"}</h2>
            <SystemButton className="primary" type="button" prominent onClick={chooseInput}>
              Choose file
            </SystemButton>
          </div>
        )}

        {result ? (
          <section className="subtitle-result" aria-label="Subtitle file">
            <h2>Subtitles ready</h2>
            <div className="result-actions">
              <button
                className="drag-subtitle"
                type="button"
                draggable
                title={result.path}
                aria-label={`${fileName(result.path)}. Drag to share or press to show in Finder.`}
                onDragStart={(event) => {
                  event.preventDefault();
                  void dragSubtitle(result.jobId);
                }}
                onClick={() => void revealPath(result.path)}
              >
                <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" fill="currentColor">
                  <circle cx="6" cy="4" r="1" /><circle cx="10" cy="4" r="1" />
                  <circle cx="6" cy="8" r="1" /><circle cx="10" cy="8" r="1" />
                  <circle cx="6" cy="12" r="1" /><circle cx="10" cy="12" r="1" />
                </svg>
                <span>{fileName(result.path)}</span>
              </button>
              <SystemButton type="button" onClick={() => void revealPath(result.path)}>
                Show in Finder
              </SystemButton>
            </div>
            <small className="field-note">
              Drag into CapCut or use <strong>Captions → Add Captions</strong>.
            </small>
          </section>
        ) : null}

        <div className={message ? "task-status" : "task-status task-status-quiet"} role="status">
          {message ? (
            <div className={`message${busy ? "" : " message-error"}`}>
              {busy && progress ? <ProgressBar progress={progress} /> : message}
            </div>
          ) : result ? <span className="visually-hidden">Subtitles ready.</span> : null}
        </div>

        {!result ? (
          <div className="task-footer">
            <div>
              <p className="output-summary">
                {language.code === "auto" ? "Detect language" : language.label}
                {script === "latin" ? " · Latin" : " · Original script"} · SRT
              </p>
              <p className="field-note">
                {inputPath && engine && !modelReady
                  ? "First use: downloads the selected speech model."
                  : "For CapCut, use the video exported from your edit."}
              </p>
            </div>
            {inputPath ? (
              <SystemButton className="primary action-button" type="submit" prominent disabled={busy}>
                {busy ? "Working…" : "Create subtitles"}
              </SystemButton>
            ) : null}
          </div>
        ) : null}

        <details className="advanced">
          <summary>More options</summary>
          <fieldset className="advanced-options" disabled={busy}>
            <div className="field">
              <label htmlFor="output-folder">Save subtitles in</label>
              <div className="picker-row">
                <input
                  id="output-folder"
                  readOnly
                  value={customOutputDir}
                  placeholder="Same folder as the video or audio file"
                />
                {customOutputDir ? (
                  <button type="button" onClick={() => setCustomOutputDir("")}>
                    Reset
                  </button>
                ) : null}
                <button type="button" onClick={chooseOutputDir}>
                  Choose folder
                </button>
              </div>
            </div>
            <div className="advanced-grid">
              <div className="field">
                <label htmlFor="speech-model">Speech model</label>
                <select
                  id="speech-model"
                  value={model}
                  onChange={(event) => setModel(event.target.value)}
                >
                  {models.map((item) => (
                    <option key={item} value={item}>
                      {friendlyModelName(item)}
                      {engine?.downloaded_models.includes(item) ? " · downloaded" : ""}
                    </option>
                  ))}
                </select>
              </div>
              <div className="field">
                <label htmlFor="speech-language">Spoken language</label>
                <select
                  id="speech-language"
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
                <label htmlFor="writing-system">Writing system</label>
                <select
                  id="writing-system"
                  value={script}
                  onChange={(event) => setScript(event.target.value)}
                >
                  <option value="latin">Latin</option>
                  <option value="auto">Keep original</option>
                </select>
              </div>
              <div className="field">
                <label htmlFor="caption-length">Words per caption</label>
                <input
                  id="caption-length"
                  type="number"
                  min={1}
                  max={8}
                  value={maxWords}
                  onChange={(event) => setMaxWords(Number(event.target.value))}
                />
              </div>
            </div>
            {result ? (
              <div className="task-footer">
                <button type="submit">Create again</button>
                {engine && !modelReady ? (
                  <small className="field-note">Downloads the selected model on first use.</small>
                ) : null}
              </div>
            ) : null}
          </fieldset>
        </details>
      </form>

      {busy && transcript.length > 0 ? (
        <section className="transcript">
          <div className="section-heading">
            <h2>Live transcript</h2>
            <span>{transcript.length} {transcript.length === 1 ? "line" : "lines"}</span>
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

      <details className="history-panel">
        <summary>Recent jobs{jobs.length ? ` (${jobs.length})` : ""}</summary>
        <div className="history-header">
          <span>
            {jobs.length === 0
              ? "Your completed and failed jobs will appear here."
              : `${jobs.length} saved job${jobs.length === 1 ? "" : "s"}`}
          </span>
          <button type="button" onClick={() => void refreshJobs()}>
            Refresh
          </button>
        </div>
        {subtitlePreview ? (
          <section className="preview-panel">
            <div className="section-heading">
              <h2>{subtitlePreview.title}</h2>
              <button type="button" onClick={() => setSubtitlePreview(null)}>
                Close preview
              </button>
            </div>
            <pre className="subtitle-preview">{subtitlePreview.contents}</pre>
          </section>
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
                    Show in Finder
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

function FileIcon() {
  return (
    <svg className="file-icon" width="36" height="36" viewBox="0 0 36 36" fill="none" aria-hidden="true">
      <path d="M9 6h12l6 6v16a2 2 0 0 1-2 2H9a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2Z" />
      <path d="M21 6v6h6M12 19h4m3 0h3m-10 5h10" />
    </svg>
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
      <SystemProgress label={progressLabel(progress.phase)} percent={progress.percent} />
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
