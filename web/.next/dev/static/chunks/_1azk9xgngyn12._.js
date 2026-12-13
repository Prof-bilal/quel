(()=>{"use strict";(globalThis.TURBOPACK||(globalThis.TURBOPACK=[])).push(["object"==typeof document?document.currentScript:void 0,"[project]/components/GhostAvatars.jsx [app-client] (ecmascript)",((__turbopack_context__) => {


__turbopack_context__.s([
    "GhostAvatar",
    ()=>GhostAvatar,
    "GhostStage",
    ()=>GhostStage
]);
var __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$compiled$2f$react$2f$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__ = __turbopack_context__.i("[project]/node_modules/next/dist/compiled/react/jsx-dev-runtime.js [app-client] (ecmascript)");
var __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$compiled$2f$react$2f$index$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__ = __turbopack_context__.i("[project]/node_modules/next/dist/compiled/react/index.js [app-client] (ecmascript)");
;
var _s = __turbopack_context__.k.signature();
"use client";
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
    return /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$compiled$2f$react$2f$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
        className: `ghost-avatar ${className}`,
        "data-small": size <= 30 ? "" : undefined,
        style: {
            "--avatar-size": `${size}px`
        },
        "aria-hidden": "true",
        children: [
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$compiled$2f$react$2f$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["jsxDEV"])("canvas", {
                width: resolution,
                height: resolution,
                "data-ghost": name,
                "data-pose": pose
            }, void 0, false, {
                fileName: "[project]/components/GhostAvatars.jsx",
                lineNumber: 15,
                columnNumber: 7
            }, this),
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$compiled$2f$react$2f$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                className: "ghost-avatar__fallback",
                "data-role": name,
                children: [
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$compiled$2f$react$2f$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                        className: "ghost-avatar__felt"
                    }, void 0, false, {
                        fileName: "[project]/components/GhostAvatars.jsx",
                        lineNumber: 17,
                        columnNumber: 9
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$compiled$2f$react$2f$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                        className: "ghost-avatar__eyes"
                    }, void 0, false, {
                        fileName: "[project]/components/GhostAvatars.jsx",
                        lineNumber: 18,
                        columnNumber: 9
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$compiled$2f$react$2f$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                        className: "ghost-avatar__smile"
                    }, void 0, false, {
                        fileName: "[project]/components/GhostAvatars.jsx",
                        lineNumber: 19,
                        columnNumber: 9
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$compiled$2f$react$2f$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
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
_c = GhostAvatar;
function GhostStage({ showcase = false }) {
    _s();
    const stage = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$compiled$2f$react$2f$index$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["useRef"])(null);
    const control = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$compiled$2f$react$2f$index$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["useRef"])(null);
    const [available, setAvailable] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$compiled$2f$react$2f$index$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["useState"])(false);
    const [paused, setPaused] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$compiled$2f$react$2f$index$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["useState"])(false);
    (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$compiled$2f$react$2f$index$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["useEffect"])({
        "GhostStage.useEffect": ()=>{
            const hero = stage.current?.closest(".hero");
            if (!hero) return;
            const animatedRegions = hero.querySelectorAll(".hero__mascots, .agent-roster");
            const visibleRegions = new Set();
            let cancelled = false;
            let dispose;
            let syncRenderer = {
                "GhostStage.useEffect.syncRenderer": ()=>{}
            }["GhostStage.useEffect.syncRenderer"];
            let pausedByVisitor = false;
            function syncMotion() {
                const active = !pausedByVisitor && visibleRegions.size > 0 && !document.hidden;
                hero.toggleAttribute("data-avatar-motion", active);
                syncRenderer();
            }
            const observer = new IntersectionObserver({
                "GhostStage.useEffect": (entries)=>{
                    for (const entry of entries){
                        if (entry.isIntersecting) visibleRegions.add(entry.target);
                        else visibleRegions.delete(entry.target);
                    }
                    syncMotion();
                }
            }["GhostStage.useEffect"]);
            animatedRegions.forEach({
                "GhostStage.useEffect": (region)=>observer.observe(region)
            }["GhostStage.useEffect"]);
            document.addEventListener("visibilitychange", syncMotion);
            control.current = ({
                "GhostStage.useEffect": (nextPaused)=>{
                    pausedByVisitor = nextPaused;
                    syncMotion();
                }
            })["GhostStage.useEffect"];
            setAvailable(true);
            async function mount() {
                const renderCanvas = document.createElement("canvas");
                const context = renderCanvas.getContext("webgl2", {
                    alpha: true,
                    antialias: true
                });
                if (!context) return;
                const [THREE, { createGhostModels }] = await Promise.all([
                    __turbopack_context__.A("[project]/node_modules/three/build/three.module.js [app-client] (ecmascript, async loader)"),
                    __turbopack_context__.A("[project]/components/ghost-models.js [app-client] (ecmascript, async loader)")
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
                syncRenderer = ({
                    "GhostStage.useEffect.mount": ()=>{
                        stop();
                        if (lost) return;
                        if (motion.matches) {
                            views.forEach({
                                "GhostStage.useEffect.mount": (view)=>draw(view)
                            }["GhostStage.useEffect.mount"]);
                        } else if (!pausedByVisitor && visibleRegions.size && !document.hidden) {
                            frame = requestAnimationFrame(animate);
                        }
                    }
                })["GhostStage.useEffect.mount"];
                function onContextLoss(event) {
                    event.preventDefault();
                    lost = true;
                    stop();
                    targets.forEach({
                        "GhostStage.useEffect.mount.onContextLoss": (canvas)=>delete canvas.dataset.ready
                    }["GhostStage.useEffect.mount.onContextLoss"]);
                }
                function onContextRestore() {
                    lost = false;
                    views.forEach({
                        "GhostStage.useEffect.mount.onContextRestore": (view)=>draw(view)
                    }["GhostStage.useEffect.mount.onContextRestore"]);
                    syncMotion();
                }
                dispose = ({
                    "GhostStage.useEffect.mount": ()=>{
                        stop();
                        motion.removeEventListener("change", syncRenderer);
                        syncRenderer = ({
                            "GhostStage.useEffect.mount": ()=>{}
                        })["GhostStage.useEffect.mount"];
                        renderer.domElement.removeEventListener("webglcontextlost", onContextLoss);
                        renderer.domElement.removeEventListener("webglcontextrestored", onContextRestore);
                        renderer.dispose();
                        renderer.forceContextLoss();
                        models.dispose();
                        targets.forEach({
                            "GhostStage.useEffect.mount": (canvas)=>delete canvas.dataset.ready
                        }["GhostStage.useEffect.mount"]);
                    }
                })["GhostStage.useEffect.mount"];
                renderer.domElement.addEventListener("webglcontextlost", onContextLoss);
                renderer.domElement.addEventListener("webglcontextrestored", onContextRestore);
                motion.addEventListener("change", syncRenderer);
                views.forEach({
                    "GhostStage.useEffect.mount": (view)=>draw(view)
                }["GhostStage.useEffect.mount"]);
                syncMotion();
            }
            mount().catch({
                "GhostStage.useEffect": ()=>dispose?.()
            }["GhostStage.useEffect"]);
            return ({
                "GhostStage.useEffect": ()=>{
                    cancelled = true;
                    control.current = null;
                    observer.disconnect();
                    document.removeEventListener("visibilitychange", syncMotion);
                    hero.removeAttribute("data-avatar-motion");
                    dispose?.();
                }
            })["GhostStage.useEffect"];
        }
    }["GhostStage.useEffect"], [
        showcase
    ]);
    return /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$compiled$2f$react$2f$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
        className: "ghost-motion",
        ref: stage,
        children: available && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$compiled$2f$react$2f$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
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
_s(GhostStage, "5kXAB/qsiwjveITlTqEBwEk5OwI=");
_c1 = GhostStage;
var _c, _c1;
__turbopack_context__.k.register(_c, "GhostAvatar");
__turbopack_context__.k.register(_c1, "GhostStage");
if (typeof globalThis.$RefreshHelpers$ === 'object' && globalThis.$RefreshHelpers !== null) {
    __turbopack_context__.k.registerExports(__turbopack_context__.m, globalThis.$RefreshHelpers$);
}
}),"[project]/node_modules/next/dist/compiled/react/cjs/react-jsx-dev-runtime.development.js [app-client] (ecmascript)",((__turbopack_context__, module, exports) => {


/**
 * @license React
 * react-jsx-dev-runtime.development.js
 *
 * Copyright (c) Meta Platforms, Inc. and affiliates.
 *
 * This source code is licensed under the MIT license found in the
 * LICENSE file in the root directory of this source tree.
 */ "production" !== ("TURBOPACK compile-time value", "development") && function() {
    function getComponentNameFromType(type) {
        if (null == type) return null;
        if ("function" === typeof type) return type.$$typeof === REACT_CLIENT_REFERENCE ? null : type.displayName || type.name || null;
        if ("string" === typeof type) return type;
        switch(type){
            case REACT_FRAGMENT_TYPE:
                return "Fragment";
            case REACT_PROFILER_TYPE:
                return "Profiler";
            case REACT_STRICT_MODE_TYPE:
                return "StrictMode";
            case REACT_SUSPENSE_TYPE:
                return "Suspense";
            case REACT_SUSPENSE_LIST_TYPE:
                return "SuspenseList";
            case REACT_ACTIVITY_TYPE:
                return "Activity";
            case REACT_VIEW_TRANSITION_TYPE:
                return "ViewTransition";
        }
        if ("object" === typeof type) switch("number" === typeof type.tag && console.error("Received an unexpected object in getComponentNameFromType(). This is likely a bug in React. Please file an issue."), type.$$typeof){
            case REACT_PORTAL_TYPE:
                return "Portal";
            case REACT_CONTEXT_TYPE:
                return type.displayName || "Context";
            case REACT_CONSUMER_TYPE:
                return (type._context.displayName || "Context") + ".Consumer";
            case REACT_FORWARD_REF_TYPE:
                var innerType = type.render;
                type = type.displayName;
                type || (type = innerType.displayName || innerType.name || "", type = "" !== type ? "ForwardRef(" + type + ")" : "ForwardRef");
                return type;
            case REACT_MEMO_TYPE:
                return innerType = type.displayName || null, null !== innerType ? innerType : getComponentNameFromType(type.type) || "Memo";
            case REACT_LAZY_TYPE:
                innerType = type._payload;
                type = type._init;
                try {
                    return getComponentNameFromType(type(innerType));
                } catch (x) {}
        }
        return null;
    }
    function testStringCoercion(value) {
        return "" + value;
    }
    function checkKeyStringCoercion(value) {
        try {
            testStringCoercion(value);
            var JSCompiler_inline_result = !1;
        } catch (e) {
            JSCompiler_inline_result = !0;
        }
        if (JSCompiler_inline_result) {
            JSCompiler_inline_result = console;
            var JSCompiler_temp_const = JSCompiler_inline_result.error;
            var JSCompiler_inline_result$jscomp$0 = "function" === typeof Symbol && Symbol.toStringTag && value[Symbol.toStringTag] || value.constructor.name || "Object";
            JSCompiler_temp_const.call(JSCompiler_inline_result, "The provided key is an unsupported type %s. This value must be coerced to a string before using it here.", JSCompiler_inline_result$jscomp$0);
            return testStringCoercion(value);
        }
    }
    function getTaskName(type) {
        if (type === REACT_FRAGMENT_TYPE) return "<>";
        if ("object" === typeof type && null !== type && type.$$typeof === REACT_LAZY_TYPE) return "<...>";
        try {
            var name = getComponentNameFromType(type);
            return name ? "<" + name + ">" : "<...>";
        } catch (x) {
            return "<...>";
        }
    }
    function getOwner() {
        var dispatcher = ReactSharedInternals.A;
        return null === dispatcher ? null : dispatcher.getOwner();
    }
    function UnknownOwner() {
        return Error("react-stack-top-frame");
    }
    function hasValidKey(config) {
        if (hasOwnProperty.call(config, "key")) {
            var getter = Object.getOwnPropertyDescriptor(config, "key").get;
            if (getter && getter.isReactWarning) return !1;
        }
        return void 0 !== config.key;
    }
    function defineKeyPropWarningGetter(props, displayName) {
        function warnAboutAccessingKey() {
            specialPropKeyWarningShown || (specialPropKeyWarningShown = !0, console.error("%s: `key` is not a prop. Trying to access it will result in `undefined` being returned. If you need to access the same value within the child component, you should pass it as a different prop. (https://react.dev/link/special-props)", displayName));
        }
        warnAboutAccessingKey.isReactWarning = !0;
        Object.defineProperty(props, "key", {
            get: warnAboutAccessingKey,
            configurable: !0
        });
    }
    function elementRefGetterWithDeprecationWarning() {
        var componentName = getComponentNameFromType(this.type);
        didWarnAboutElementRef[componentName] || (didWarnAboutElementRef[componentName] = !0, console.error("Accessing element.ref was removed in React 19. ref is now a regular prop. It will be removed from the JSX Element type in a future release."));
        componentName = this.props.ref;
        return void 0 !== componentName ? componentName : null;
    }
    function ReactElement(type, key, props, owner, debugStack, debugTask) {
        var refProp = props.ref;
        type = {
            $$typeof: REACT_ELEMENT_TYPE,
            type: type,
            key: key,
            props: props,
            _owner: owner
        };
        null !== (void 0 !== refProp ? refProp : null) ? Object.defineProperty(type, "ref", {
            enumerable: !1,
            get: elementRefGetterWithDeprecationWarning
        }) : Object.defineProperty(type, "ref", {
            enumerable: !1,
            value: null
        });
        type._store = {};
        Object.defineProperty(type._store, "validated", {
            configurable: !1,
            enumerable: !1,
            writable: !0,
            value: 0
        });
        Object.defineProperty(type, "_debugInfo", {
            configurable: !1,
            enumerable: !1,
            writable: !0,
            value: null
        });
        Object.defineProperty(type, "_debugStack", {
            configurable: !1,
            enumerable: !1,
            writable: !0,
            value: debugStack
        });
        Object.defineProperty(type, "_debugTask", {
            configurable: !1,
            enumerable: !1,
            writable: !0,
            value: debugTask
        });
        Object.freeze && (Object.freeze(type.props), Object.freeze(type));
        return type;
    }
    function jsxDEVImpl(type, config, maybeKey, isStaticChildren, debugStack, debugTask) {
        var children = config.children;
        if (void 0 !== children) if (isStaticChildren) if (isArrayImpl(children)) {
            for(isStaticChildren = 0; isStaticChildren < children.length; isStaticChildren++)validateChildKeys(children[isStaticChildren]);
            Object.freeze && Object.freeze(children);
        } else console.error("React.jsx: Static children should always be an array. You are likely explicitly calling React.jsxs or React.jsxDEV. Use the Babel transform instead.");
        else validateChildKeys(children);
        if (hasOwnProperty.call(config, "key")) {
            children = getComponentNameFromType(type);
            var keys = Object.keys(config).filter(function(k) {
                return "key" !== k;
            });
            isStaticChildren = 0 < keys.length ? "{key: someKey, " + keys.join(": ..., ") + ": ...}" : "{key: someKey}";
            didWarnAboutKeySpread[children + isStaticChildren] || (keys = 0 < keys.length ? "{" + keys.join(": ..., ") + ": ...}" : "{}", console.error('A props object containing a "key" prop is being spread into JSX:\n  let props = %s;\n  <%s {...props} />\nReact keys must be passed directly to JSX without using spread:\n  let props = %s;\n  <%s key={someKey} {...props} />', isStaticChildren, children, keys, children), didWarnAboutKeySpread[children + isStaticChildren] = !0);
        }
        children = null;
        void 0 !== maybeKey && (checkKeyStringCoercion(maybeKey), children = "" + maybeKey);
        hasValidKey(config) && (checkKeyStringCoercion(config.key), children = "" + config.key);
        if ("key" in config) {
            maybeKey = {};
            for(var propName in config)"key" !== propName && (maybeKey[propName] = config[propName]);
        } else maybeKey = config;
        children && defineKeyPropWarningGetter(maybeKey, "function" === typeof type ? type.displayName || type.name || "Unknown" : type);
        return ReactElement(type, children, maybeKey, getOwner(), debugStack, debugTask);
    }
    function validateChildKeys(node) {
        isValidElement(node) ? node._store && (node._store.validated = 1) : "object" === typeof node && null !== node && node.$$typeof === REACT_LAZY_TYPE && ("fulfilled" === node._payload.status && isValidElement(node._payload.value) ? node._payload.value._store && (node._payload.value._store.validated = 1) : node._store && (node._store.validated = 1));
    }
    function isValidElement(object) {
        return "object" === typeof object && null !== object && object.$$typeof === REACT_ELEMENT_TYPE;
    }
    var React = __turbopack_context__.r("[project]/node_modules/next/dist/compiled/react/index.js [app-client] (ecmascript)"), REACT_ELEMENT_TYPE = Symbol.for("react.transitional.element"), REACT_PORTAL_TYPE = Symbol.for("react.portal"), REACT_FRAGMENT_TYPE = Symbol.for("react.fragment"), REACT_STRICT_MODE_TYPE = Symbol.for("react.strict_mode"), REACT_PROFILER_TYPE = Symbol.for("react.profiler"), REACT_CONSUMER_TYPE = Symbol.for("react.consumer"), REACT_CONTEXT_TYPE = Symbol.for("react.context"), REACT_FORWARD_REF_TYPE = Symbol.for("react.forward_ref"), REACT_SUSPENSE_TYPE = Symbol.for("react.suspense"), REACT_SUSPENSE_LIST_TYPE = Symbol.for("react.suspense_list"), REACT_MEMO_TYPE = Symbol.for("react.memo"), REACT_LAZY_TYPE = Symbol.for("react.lazy"), REACT_ACTIVITY_TYPE = Symbol.for("react.activity"), REACT_VIEW_TRANSITION_TYPE = Symbol.for("react.view_transition"), REACT_CLIENT_REFERENCE = Symbol.for("react.client.reference"), ReactSharedInternals = React.__CLIENT_INTERNALS_DO_NOT_USE_OR_WARN_USERS_THEY_CANNOT_UPGRADE, hasOwnProperty = Object.prototype.hasOwnProperty, isArrayImpl = Array.isArray, createTask = console.createTask ? console.createTask : function() {
        return null;
    };
    React = {
        react_stack_bottom_frame: function(callStackForError) {
            return callStackForError();
        }
    };
    var specialPropKeyWarningShown;
    var didWarnAboutElementRef = {};
    var unknownOwnerDebugStack = React.react_stack_bottom_frame.bind(React, UnknownOwner)();
    var unknownOwnerDebugTask = createTask(getTaskName(UnknownOwner));
    var didWarnAboutKeySpread = {};
    exports.Fragment = REACT_FRAGMENT_TYPE;
    exports.jsxDEV = function(type, config, maybeKey, isStaticChildren) {
        var trackActualOwner = 1e4 > ReactSharedInternals.recentlyCreatedOwnerStacks++;
        if (trackActualOwner) {
            var previousStackTraceLimit = Error.stackTraceLimit;
            Error.stackTraceLimit = 10;
            var debugStackDEV = Error("react-stack-top-frame");
            Error.stackTraceLimit = previousStackTraceLimit;
        } else debugStackDEV = unknownOwnerDebugStack;
        return jsxDEVImpl(type, config, maybeKey, isStaticChildren, debugStackDEV, trackActualOwner ? createTask(getTaskName(type)) : unknownOwnerDebugTask);
    };
}();
}),"[project]/node_modules/next/dist/compiled/react/jsx-dev-runtime.js [app-client] (ecmascript)",((__turbopack_context__, module, exports) => {


if ("TURBOPACK compile-time falsy", 0) //TURBOPACK unreachable
;
else {
    module.exports = __turbopack_context__.r("[project]/node_modules/next/dist/compiled/react/cjs/react-jsx-dev-runtime.development.js [app-client] (ecmascript)");
}
})]);})()

//# sourceMappingURL=_1azk9xgngyn12._.js.map