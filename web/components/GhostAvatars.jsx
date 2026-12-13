"use client";

import { useEffect, useRef, useState } from "react";

const WOOL = {
  ghost: "#ffbf55",
  core: "#ffbd4e",
  scout: "#9bdad2",
  builder: "#bdadf5",
  studio: "#ff9f8b",
};

export function GhostAvatar({ name = "ghost", size, className = "" }) {
  const resolution = size > 30 ? 320 : 64;
  return (
    <span className={`ghost-avatar ${className}`} data-small={size <= 30 ? "" : undefined} style={{ "--wool": WOOL[name], "--avatar-size": `${size}px` }} aria-hidden="true">
      <canvas width={resolution} height={resolution} data-ghost={name} />
      <span className="ghost-avatar__fallback" data-role={name}>
        <span className="ghost-avatar__felt" />
        <span className="ghost-avatar__eyes" />
        <span className="ghost-avatar__smile" />
        <span className="ghost-avatar__prop" />
      </span>
    </span>
  );
}

export function GhostStage({ showcase = false, compact = false }) {
  const stage = useRef(null);
  const control = useRef(null);
  const [available, setAvailable] = useState(false);
  const [paused, setPaused] = useState(false);

  useEffect(() => {
    const hero = stage.current?.closest(".hero");
    if (!hero) return;
    const animatedRegions = hero.querySelectorAll(".hero__mascots, .team-preview, .agent-roster, #demo");
    const visibleRegions = new Set();
    let cancelled = false;
    let dispose;
    let syncRenderer = () => {};
    let pausedByVisitor = false;

    function syncMotion() {
      const active = !pausedByVisitor && visibleRegions.size > 0 && !document.hidden;
      hero.toggleAttribute("data-avatar-motion", active);
      syncRenderer();
    }

    const observer = new IntersectionObserver((entries) => {
      for (const entry of entries) {
        if (entry.isIntersecting) visibleRegions.add(entry.target);
        else visibleRegions.delete(entry.target);
      }
      syncMotion();
    });
    animatedRegions.forEach((region) => observer.observe(region));
    document.addEventListener("visibilitychange", syncMotion);
    control.current = (nextPaused) => {
      pausedByVisitor = nextPaused;
      syncMotion();
    };
    setAvailable(true);

    async function mount() {
      const renderCanvas = document.createElement("canvas");
      const context = renderCanvas.getContext("webgl2", { alpha: true, antialias: true });
      if (!context) return;

      const [THREE, { createGhostModels }] = await Promise.all([
        import("three"),
        import("./ghost-models"),
      ]);
      if (cancelled) return;

      let targets = [];
      const renderer = new THREE.WebGLRenderer({ canvas: renderCanvas, context, alpha: true });

      const models = createGhostModels();
      const scene = new THREE.Scene();
      scene.add(new THREE.HemisphereLight("#fff6e9", "#836451", 2.05));
      const key = new THREE.DirectionalLight("#fff2de", 2.3);
      key.position.set(-3, 4, 5);
      scene.add(key);
      const rim = new THREE.DirectionalLight("#ffac79", 1.3);
      rim.position.set(3, 1, -4);
      scene.add(rim);

      const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0.1, 15);
      camera.position.set(0, 0.24, 5);
      camera.lookAt(0, 0.055, 0);
      renderer.setSize(320, 320, false);
      renderer.setClearColor(0x000000, 0);
      renderer.toneMapping = THREE.ACESFilmicToneMapping;

      // Render each role once and copy it to the roster and runtime canvases.
      const views = new Map();
      function collectSurfaces() {
        targets = [...hero.querySelectorAll("canvas[data-ghost]")];
        views.forEach((view) => { view.surfaces.length = 0; });
        for (const canvas of targets) {
          const context = canvas.getContext("2d");
          if (!context) continue;
          const key = canvas.dataset.ghost;
          if (!views.has(key)) {
            views.set(key, {
              model: models.ghost(key, WOOL[key]),
              button: canvas.closest(".perch"),
              blinkOffset: views.size * 0.47,
              surfaces: [],
            });
          }
          views.get(key).surfaces.push(context);
        }

      }
      collectSurfaces();

      function draw(view, seconds = 0) {
        const { model: { group, eyes, arms }, button, blinkOffset, surfaces } = view;
        const selected = button?.getAttribute("aria-pressed") === "true";
        const phase = seconds * 1.75 + blinkOffset * 3;
        const blinkTime = (seconds + blinkOffset) % (3.1 + blinkOffset * 0.5);
        const blink = seconds ? Math.max(0, 1 - Math.abs(blinkTime - 2.1) / 0.115) : 0;
        for (const eye of eyes) eye.scale.y = 0.11 * (1 - blink * 0.91);

        const moving = showcase && seconds > 0 && (button || !compact);
        const sway = moving ? Math.sin(phase) : 0;
        const turn = moving ? Math.cos(phase * 0.8) : 0;
        group.position.y = sway * 0.072;
        group.rotation.y = -0.15 + turn * 0.23;
        group.rotation.z = sway * 0.07;
        arms[1].rotation.z = selected ? 0.55 + sway * 0.39 : -0.52;

        scene.add(group);
        renderer.render(scene, camera);
        scene.remove(group);

        for (const context of surfaces) {
          const { canvas } = context;
          context.clearRect(0, 0, canvas.width, canvas.height);
          context.drawImage(renderer.domElement, 0, 0, canvas.width, canvas.height);
          canvas.dataset.ready = "";
        }
      }

      const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
      let frame;
      let elapsed = 0;
      let previousFrame;
      let lost = false;

      function stop() {
        cancelAnimationFrame(frame);
        frame = undefined;
        previousFrame = undefined;
      }

      function animate(now) {
        previousFrame ??= now;
        const delta = now - previousFrame;
        if (delta >= 30) {
          elapsed += Math.min(delta, 80) / 1000;
          previousFrame = now;
          for (const view of views.values()) draw(view, elapsed);
        }
        frame = requestAnimationFrame(animate);
      }

      syncRenderer = () => {
        stop();
        if (lost) return;
        if (motion.matches) {
          views.forEach((view) => draw(view));
        } else if (!pausedByVisitor && visibleRegions.size && !document.hidden) {
          frame = requestAnimationFrame(animate);
        }
      };

      function onContextLoss(event) {
        event.preventDefault();
        lost = true;
        stop();
        targets.forEach((canvas) => delete canvas.dataset.ready);
      }

      function onContextRestore() {
        lost = false;
        views.forEach((view) => draw(view));
        syncMotion();
      }

      // The desktop mounts new canvases as agents are created and panels change.
      const panels = new MutationObserver(() => {
        collectSurfaces();
        if (!lost && !frame) views.forEach((view) => draw(view, motion.matches ? 0 : elapsed));
      });
      const desktop = hero.querySelector("#demo");
      if (desktop) panels.observe(desktop, { childList: true, subtree: true });

      dispose = () => {
        panels.disconnect();
        stop();
        motion.removeEventListener("change", syncRenderer);
        syncRenderer = () => {};
        renderer.domElement.removeEventListener("webglcontextlost", onContextLoss);
        renderer.domElement.removeEventListener("webglcontextrestored", onContextRestore);
        renderer.dispose();
        renderer.forceContextLoss();
        models.dispose();
        targets.forEach((canvas) => delete canvas.dataset.ready);
      };

      renderer.domElement.addEventListener("webglcontextlost", onContextLoss);
      renderer.domElement.addEventListener("webglcontextrestored", onContextRestore);
      motion.addEventListener("change", syncRenderer);
      views.forEach((view) => draw(view));
      syncMotion();
    }

    mount().catch(() => dispose?.());
    return () => {
      cancelled = true;
      control.current = null;
      observer.disconnect();
      document.removeEventListener("visibilitychange", syncMotion);
      hero.removeAttribute("data-avatar-motion");
      dispose?.();
    };
  }, [showcase, compact]);
  return (
    <div className="ghost-motion" ref={stage}>
      {available && (
        <button type="button" aria-label={paused ? "Play avatar animation" : "Pause avatar animation"} onClick={() => {
          const nextPaused = !paused;
          control.current?.(nextPaused);
          setPaused(nextPaused);
        }}>
          {compact ? (paused ? "▶" : "Ⅱ") : (paused ? "Play avatar animation" : "Pause avatar animation")}
        </button>
      )}
    </div>
  );
}
