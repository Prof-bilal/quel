(()=>{"use strict";module.exports=["[project]/components/GhostAvatars.jsx [app-ssr] (ecmascript)",((__turbopack_context__) => {


__turbopack_context__.s([
    "GhostAvatar",
    ()=>GhostAvatar,
    "GhostStage",
    ()=>GhostStage
]);
var __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__ = __turbopack_context__.i("[project]/node_modules/next/dist/server/route-modules/app-page/vendored/ssr/react-jsx-dev-runtime.js [app-ssr] (ecmascript)");
var __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__ = __turbopack_context__.i("[project]/node_modules/next/dist/server/route-modules/app-page/vendored/ssr/react.js [app-ssr] (ecmascript)");
"use client";
;
;
const POSES = {
    left: {
        turn: 0.38,
        tilt: -0.25,
        phase: 0
    },
    center: {
        turn: -0.12,
        tilt: 0.12,
        phase: 1.3
    },
    right: {
        turn: -0.42,
        tilt: 0.25,
        phase: 2.6
    }
};
function GhostAvatar({ name = "ghost", size, pose, className = "" }) {
    const resolution = size > 30 ? 224 : 64;
    return /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
        className: `ghost-avatar ${className}`,
        "data-small": size <= 30 ? "" : undefined,
        style: {
            "--avatar-size": `${size}px`
        },
        "aria-hidden": "true",
        children: [
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("canvas", {
                width: resolution,
                height: resolution,
                "data-ghost": name,
                "data-pose": pose
            }, void 0, false, {
                fileName: "[project]/components/GhostAvatars.jsx",
                lineNumber: 15,
                columnNumber: 7
            }, this),
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                className: "ghost-avatar__fallback",
                "data-role": name,
                children: [
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                        className: "ghost-avatar__felt"
                    }, void 0, false, {
                        fileName: "[project]/components/GhostAvatars.jsx",
                        lineNumber: 17,
                        columnNumber: 9
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                        className: "ghost-avatar__eyes"
                    }, void 0, false, {
                        fileName: "[project]/components/GhostAvatars.jsx",
                        lineNumber: 18,
                        columnNumber: 9
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                        className: "ghost-avatar__smile"
                    }, void 0, false, {
                        fileName: "[project]/components/GhostAvatars.jsx",
                        lineNumber: 19,
                        columnNumber: 9
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                        className: "ghost-avatar__prop"
                    }, void 0, false, {
                        fileName: "[project]/components/GhostAvatars.jsx",
                        lineNumber: 20,
                        columnNumber: 9
                    }, this)
                ]
            }, void 0, true, {
                fileName: "[project]/components/GhostAvatars.jsx",
                lineNumber: 16,
                columnNumber: 7
            }, this)
        ]
    }, void 0, true, {
        fileName: "[project]/components/GhostAvatars.jsx",
        lineNumber: 14,
        columnNumber: 5
    }, this);
}
function GhostStage({ showcase = false }) {
    const stage = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useRef"])(null);
    const control = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useRef"])(null);
    const [available, setAvailable] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])(false);
    const [paused, setPaused] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])(false);
    (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useEffect"])(()=>{
        const hero = stage.current?.closest(".hero");
        if (!hero) return;
        const animatedRegions = hero.querySelectorAll(".hero__mascots, .agent-roster");
        const visibleRegions = new Set();
        let cancelled = false;
        let dispose;
        let syncRenderer = ()=>{};
        let pausedByVisitor = false;
        function syncMotion() {
            const active = !pausedByVisitor && visibleRegions.size > 0 && !document.hidden;
            hero.toggleAttribute("data-avatar-motion", active);
            syncRenderer();
        }
        const observer = new IntersectionObserver((entries)=>{
            for (const entry of entries){
                if (entry.isIntersecting) visibleRegions.add(entry.target);
                else visibleRegions.delete(entry.target);
            }
            syncMotion();
        });
        animatedRegions.forEach((region)=>observer.observe(region));
        document.addEventListener("visibilitychange", syncMotion);
        control.current = (nextPaused)=>{
            pausedByVisitor = nextPaused;
            syncMotion();
        };
        setAvailable(true);
        async function mount() {
            const renderCanvas = document.createElement("canvas");
            const context = renderCanvas.getContext("webgl2", {
                alpha: true,
                antialias: true
            });
            if (!context) return;
            const [THREE, { createGhostModels }] = await Promise.all([
                __turbopack_context__.A("[project]/node_modules/three/build/three.module.js [app-ssr] (ecmascript, async loader)"),
                __turbopack_context__.A("[project]/components/ghost-models.js [app-ssr] (ecmascript, async loader)")
            ]);
            if (cancelled) return;
            const targets = [
                ...hero.querySelectorAll("canvas[data-ghost]")
            ];
            const brand = document.querySelector(".brand canvas[data-ghost]");
            if (brand) targets.push(brand);
            const renderer = new THREE.WebGLRenderer({
                canvas: renderCanvas,
                context,
                alpha: true
            });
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
            renderer.setSize(224, 224, false);
            renderer.setClearColor(0x000000, 0);
            renderer.toneMapping = THREE.ACESFilmicToneMapping;
            // Render each role once and copy it to the roster and runtime canvases.
            const views = new Map();
            for (const canvas of targets){
                const context = canvas.getContext("2d");
                if (!context) continue;
                const { ghost, pose } = canvas.dataset;
                const key = pose ?? ghost;
                if (!views.has(key)) {
                    views.set(key, {
                        model: models.ghost(ghost),
                        pose: POSES[pose],
                        blinkOffset: views.size * 0.47,
                        surfaces: []
                    });
                }
                views.get(key).surfaces.push(context);
            }
            function draw(view, seconds = 0) {
                const { model: { group, eyes, arms }, pose, blinkOffset, surfaces } = view;
                const phase = seconds * 1.7 + (pose?.phase ?? blinkOffset);
                const blinkPeriod = 3.2 + (pose?.phase ?? 0) * 0.4;
                const blinkTime = (seconds + blinkOffset) % blinkPeriod;
                const blink = seconds ? Math.max(0, 1 - Math.abs(blinkTime - 2.1) / 0.115) : 0;
                for (const eye of eyes)eye.scale.y = 0.094 * (1 - blink * 0.91);
                group.rotation.y = pose?.turn ?? -0.18;
                group.rotation.z = pose?.tilt ?? 0;
                group.position.set(0, 0, 0);
                if (pose && seconds) {
                    group.position.x = Math.cos(phase * 0.68) * 0.083;
                    group.position.y = Math.sin(phase) * 0.12;
                    group.rotation.y += Math.sin(phase * 0.85) * 0.28;
                    group.rotation.z += Math.cos(phase) * 0.09;
                    arms[1].rotation.z = 0.69 + 0.25 * Math.sin(phase * 2.7);
                } else if (pose) {
                    arms[1].rotation.z = 0.69;
                } else if (showcase && seconds) {
                    group.position.y = Math.sin(phase) * 0.065;
                    group.rotation.y += Math.cos(phase) * 0.22;
                }
                scene.add(group);
                renderer.render(scene, camera);
                scene.remove(group);
                for (const context of surfaces){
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
                    for (const view of views.values())draw(view, elapsed);
                }
                frame = requestAnimationFrame(animate);
            }
            syncRenderer = ()=>{
                stop();
                if (lost) return;
                if (motion.matches) {
                    views.forEach((view)=>draw(view));
                } else if (!pausedByVisitor && visibleRegions.size && !document.hidden) {
                    frame = requestAnimationFrame(animate);
                }
            };
            function onContextLoss(event) {
                event.preventDefault();
                lost = true;
                stop();
                targets.forEach((canvas)=>delete canvas.dataset.ready);
            }
            function onContextRestore() {
                lost = false;
                views.forEach((view)=>draw(view));
                syncMotion();
            }
            dispose = ()=>{
                stop();
                motion.removeEventListener("change", syncRenderer);
                syncRenderer = ()=>{};
                renderer.domElement.removeEventListener("webglcontextlost", onContextLoss);
                renderer.domElement.removeEventListener("webglcontextrestored", onContextRestore);
                renderer.dispose();
                renderer.forceContextLoss();
                models.dispose();
                targets.forEach((canvas)=>delete canvas.dataset.ready);
            };
            renderer.domElement.addEventListener("webglcontextlost", onContextLoss);
            renderer.domElement.addEventListener("webglcontextrestored", onContextRestore);
            motion.addEventListener("change", syncRenderer);
            views.forEach((view)=>draw(view));
            syncMotion();
        }
        mount().catch(()=>dispose?.());
        return ()=>{
            cancelled = true;
            control.current = null;
            observer.disconnect();
            document.removeEventListener("visibilitychange", syncMotion);
            hero.removeAttribute("data-avatar-motion");
            dispose?.();
        };
    }, [
        showcase
    ]);
    return /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
        className: "ghost-motion",
        ref: stage,
        children: available && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
            type: "button",
            onClick: ()=>{
                const nextPaused = !paused;
                control.current?.(nextPaused);
                setPaused(nextPaused);
            },
            children: paused ? "Play avatar animation" : "Pause avatar animation"
        }, void 0, false, {
            fileName: "[project]/components/GhostAvatars.jsx",
            lineNumber: 228,
            columnNumber: 9
        }, this)
    }, void 0, false, {
        fileName: "[project]/components/GhostAvatars.jsx",
        lineNumber: 226,
        columnNumber: 5
    }, this);
}
}),"[project]/node_modules/next/dist/server/route-modules/app-page/vendored/ssr/react-jsx-dev-runtime.js [app-ssr] (ecmascript)",((__turbopack_context__, module, exports) => {


module.exports = __turbopack_context__.r("[project]/node_modules/next/dist/server/route-modules/app-page/module.compiled.js [app-ssr] (ecmascript)").vendored['react-ssr'].ReactJsxDevRuntime;
})];})()

//# sourceMappingURL=_1av8wepwc8fqe._.js.map