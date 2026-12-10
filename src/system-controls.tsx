import {
  createComponent,
  removeComponent,
  updateComponent,
  type ComponentEvent,
  type ComponentProps,
} from "@sosweetham/tauri-plugin-system-components-api";
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useId, useRef, useState, type ButtonHTMLAttributes } from "react";

function useSystemControl<T extends HTMLElement>(
  kind: "button" | "progress",
  props: ComponentProps,
  enabled: boolean,
) {
  const controlId = useId();
  const mount = useRef(0);
  const element = useRef<T>(null);
  const options = useRef(props);
  const scheduleUpdate = useRef<() => void>(undefined);
  const [native, setNative] = useState(false);

  useEffect(() => {
    options.current = props;
    scheduleUpdate.current?.();
  }, [props]);

  useEffect(() => {
    const anchor = element.current;
    if (!enabled || !anchor || !isTauri()) {
      setNative(false);
      return;
    }

    const id = `${controlId}-${++mount.current}`;
    let active = true;
    let ready = false;
    let installed = false;
    let frame = 0;
    let pending = Promise.resolve();

    async function remove() {
      if (!installed) return;
      await removeComponent(id);
      installed = false;
    }

    async function sync() {
      if (!active || !anchor) return;
      const { left, top, width, height, right, bottom } = anchor.getBoundingClientRect();
      if (!width || !height || left < 0 || top < 0 || right > innerWidth || bottom > innerHeight) {
        await remove();
        if (active) setNative(false);
        return;
      }
      const props = { ...options.current, x: left, y: top, width, height };
      if (installed) {
        await updateComponent(id, props);
      } else {
        await createComponent({ id, kind, anchor: "absolute", props });
        installed = true;
      }
      if (active) setNative(true);
    }

    function schedule() {
      if (!active || !ready || frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        pending = pending.then(sync).catch(() => {
          if (active) setNative(false);
          active = false;
          return remove().catch(() => {});
        });
      });
    }

    const listener = kind === "button"
      ? listen<ComponentEvent>("system-components://component-event", ({ payload }) => {
        if (active && payload.id === id && payload.event === "click") anchor.click();
      })
      : Promise.resolve(undefined);
    void listener.then(() => {
      ready = true;
      schedule();
    }, () => { active = false; });

    scheduleUpdate.current = schedule;
    const observer = new ResizeObserver(schedule);
    observer.observe(anchor);
    observer.observe(document.body);
    window.addEventListener("resize", schedule);
    window.addEventListener("scroll", schedule);

    return () => {
      active = false;
      scheduleUpdate.current = undefined;
      cancelAnimationFrame(frame);
      observer.disconnect();
      window.removeEventListener("resize", schedule);
      window.removeEventListener("scroll", schedule);
      void listener.then((unlisten) => unlisten?.(), () => {});
      void pending.then(remove).catch(() => {});
    };
  }, [controlId, enabled, kind]);

  return { element, native: native && enabled };
}

type SystemButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  children: string;
  prominent?: boolean;
};

export function SystemButton({ children, prominent, className = "", ...button }: SystemButtonProps) {
  const { element, native } = useSystemControl<HTMLButtonElement>(
    "button", { label: children, prominent }, !button.disabled,
  );
  return (
    <button
      {...button}
      ref={element}
      className={`${className} system-button${native ? " native-control-mounted" : ""}`}
    >
      {children}
    </button>
  );
}

export function SystemProgress({ label, percent }: { label: string; percent: number | null }) {
  const { element, native } = useSystemControl<HTMLDivElement>(
    "progress", { value: percent ?? 0, max: 100 }, percent !== null,
  );
  return (
    <div
      ref={element}
      className={`progress-track${percent === null ? " indeterminate" : ""}${native ? " native-control-mounted" : ""}`}
      role="progressbar"
      aria-label={label}
      aria-valuenow={percent ?? undefined}
    >
      <div className="progress-fill" style={percent !== null ? { width: `${percent}%` } : undefined} />
    </div>
  );
}
