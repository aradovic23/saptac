import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import { FormEvent, useEffect, useState, useTransition } from 'react';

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

const languages = [
  { code: 'sr', label: 'Serbian' },
  { code: 'hr', label: 'Croatian' },
  { code: 'bs', label: 'Bosnian' },
  { code: 'en', label: 'English' },
  { code: 'auto', label: 'Auto detect' },
];

const models = ['large-v3-turbo-q8_0', 'large-v3-turbo', 'large-v3', 'medium', 'small'];

export default function App() {
  const [engine, setEngine] = useState<EngineState | null>(null);
  const [jobs, setJobs] = useState<Job[]>([]);
  const [inputPath, setInputPath] = useState('');
  const [outputDir, setOutputDir] = useState('');
  const [model, setModel] = useState('large-v3-turbo-q8_0');
  const [languageCode, setLanguageCode] = useState('sr');
  const [script, setScript] = useState('latin');
  const [maxWords, setMaxWords] = useState(3);
  const [message, setMessage] = useState('Checking models...');
  const [progress, setProgress] = useState<ProgressEvent | null>(null);
  const [isPending, startTransition] = useTransition();
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void listen<ProgressEvent>('saptac://progress', (event) => {
      setProgress(event.payload);
      setMessage(event.payload.message);
    }).then((cleanup) => {
      unlisten = cleanup;
    });
    void refresh();

    return () => {
      unlisten?.();
    };
  }, []);

  async function refresh() {
    const [engineState, history] = await Promise.all([
      invoke<EngineState>('check_engine'),
      invoke<Job[]>('list_jobs'),
    ]);
    setEngine(engineState);
    setJobs(history);
    setMessage(engineState.install_status === 'ready' ? 'Ready.' : 'Download a model to begin.');
  }

  async function installEngine() {
    setBusy(true);
    setProgress({ phase: 'setup', message: `Starting ${model} download...`, percent: 0 });
    setMessage(`Downloading ${model}. This can take several minutes...`);
    try {
      const engineState = await invoke<EngineState>('install_engine', { modelName: model });
      setEngine(engineState);
      setProgress({ phase: 'setup', message: `${model} is ready.`, percent: 100 });
      setMessage(`${model} downloaded.`);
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
          name: 'Media',
          extensions: ['mp4', 'mov', 'm4v', 'mp3', 'm4a', 'wav', 'aac', 'flac'],
        },
      ],
    });
    if (typeof selected === 'string') {
      setInputPath(selected);
      if (!outputDir) {
        setOutputDir(selected.slice(0, selected.lastIndexOf('/')));
      }
    }
  }

  async function chooseOutputDir() {
    const selected = await open({ multiple: false, directory: true });
    if (typeof selected === 'string') {
      setOutputDir(selected);
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    const language = languages.find((item) => item.code === languageCode) ?? languages[0];
    setBusy(true);
    setProgress({ phase: 'job', message: 'Starting transcription...', percent: 0 });
    setMessage('Transcribing. This can take a while...');
    try {
      const job = await invoke<Job>('start_transcode', {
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
      setMessage(`Done: ${job.output_path ?? 'SRT created'}`);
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
    await invoke('open_path', { path });
  }

  async function revealPath(path: string) {
    await invoke('reveal_path', { path });
  }

  const modelReady = engine?.downloaded_models.includes(model) ?? false;
  const engineReady = engine?.install_status === 'ready' && modelReady;

  return (
    <main className="shell">
      <section className="hero">
        <div>
          <p className="eyebrow">macOS subtitle transcriber</p>
          <h1>Saptac</h1>
          <p className="lede">Create short Serbian Latin SRT captions from video or audio files.</p>
        </div>
        <div className={`status ${modelReady ? 'ready' : 'missing'}`}>
          <span>{modelReady ? 'Model ready' : 'Model not downloaded'}</span>
          <small>{modelReady ? model : 'Download the selected model first'}</small>
        </div>
      </section>

      <form className="card form" onSubmit={submit}>
        <div className="field wide">
          <label>Input video or audio</label>
          <div className="picker-row">
            <input readOnly value={inputPath} placeholder="Choose an MP4, MOV, MP3, WAV..." />
            <button type="button" onClick={chooseInput}>Choose</button>
          </div>
        </div>

        <div className="field wide">
          <label>Output folder</label>
          <div className="picker-row">
            <input readOnly value={outputDir} placeholder="Choose where the SRT should be saved" />
            <button type="button" onClick={chooseOutputDir}>Choose</button>
          </div>
        </div>

        <div className="field">
          <label>Model</label>
          <select value={model} onChange={(event) => setModel(event.target.value)}>
            {models.map((item) => <option key={item} value={item}>{item}{engine?.downloaded_models.includes(item) ? ' (downloaded)' : ''}</option>)}
          </select>
        </div>

        <div className="field model-action">
          <label>Model file</label>
          <button type="button" disabled={busy || modelReady} onClick={installEngine}>
            {modelReady ? 'Downloaded' : busy ? 'Downloading...' : 'Download selected'}
          </button>
        </div>

        <div className="field">
          <label>Language</label>
          <select value={languageCode} onChange={(event) => setLanguageCode(event.target.value)}>
            {languages.map((item) => <option key={item.code} value={item.code}>{item.label}</option>)}
          </select>
        </div>

        <div className="field">
          <label>Script</label>
          <select value={script} onChange={(event) => setScript(event.target.value)}>
            <option value="latin">Latin</option>
            <option value="auto">Auto</option>
          </select>
        </div>

        <div className="field">
          <label>Max words</label>
          <input type="number" min={1} max={8} value={maxWords} onChange={(event) => setMaxWords(Number(event.target.value))} />
        </div>

        <button className="primary submit" type="submit" disabled={!engineReady || busy || !inputPath || !outputDir}>
          {busy ? 'Working...' : 'Create SRT'}
        </button>
      </form>

      <section className="message" aria-live="polite">
        {isPending ? 'Refreshing history...' : message}
        {progress ? <ProgressBar progress={progress} /> : null}
      </section>

      <section className="card history">
        <div className="section-heading">
          <h2>Recent jobs</h2>
          <button type="button" onClick={() => void refresh()}>Refresh</button>
        </div>
        {jobs.length === 0 ? <p className="empty">No jobs yet.</p> : null}
        <div className="jobs-list">
          {jobs.map((job) => (
            <article className="job" key={job.id}>
              <div>
                <strong>{fileName(job.input_path)}</strong>
                <p>{job.language_label} / {job.script} / {job.model} / {job.max_words_per_caption} words</p>
                {job.error_message ? <p className="error">{job.error_message}</p> : null}
              </div>
              <span className={`pill ${job.status}`}>{job.status}</span>
              <div className="job-actions">
                {job.output_path ? <button type="button" onClick={() => void openPath(job.output_path!)}>Open</button> : null}
                {job.output_path ? <button type="button" onClick={() => void revealPath(job.output_path!)}>Reveal</button> : null}
              </div>
            </article>
          ))}
        </div>
      </section>
    </main>
  );
}

function fileName(path: string) {
  return path.split('/').pop() || path;
}

function ProgressBar({ progress }: { progress: ProgressEvent }) {
  const hasPercent = typeof progress.percent === 'number';
  return (
    <div className="progress-block">
      <div className="progress-meta">
        <span>{progress.phase}</span>
        <span>{hasPercent ? `${Math.round(progress.percent ?? 0)}%` : 'working'}</span>
      </div>
      <div className={`progress-track ${hasPercent ? '' : 'indeterminate'}`}>
        <div className="progress-fill" style={hasPercent ? { width: `${progress.percent}%` } : undefined} />
      </div>
    </div>
  );
}
