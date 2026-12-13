module.exports=[(()=>{"use strict";return["[project]/components/AgentWordmark.jsx [app-ssr] (ecmascript)",((__turbopack_context__) => {


__turbopack_context__.s([
    "default",
    ()=>AgentWordmark
]);
var __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__ = __turbopack_context__.i("[project]/node_modules/next/dist/server/route-modules/app-page/vendored/ssr/react-jsx-dev-runtime.js [app-ssr] (ecmascript)");
var __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__ = __turbopack_context__.i("[project]/node_modules/next/dist/server/route-modules/app-page/vendored/ssr/react.js [app-ssr] (ecmascript)");
var __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$GhostAvatars$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__ = __turbopack_context__.i("[project]/components/GhostAvatars.jsx [app-ssr] (ecmascript)");
"use client";
;
;
;
function AgentWordmark({ agents }) {
    const [selected, setSelected] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])(0);
    const current = agents[selected];
    return /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
        className: "hero__intro",
        children: [
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("p", {
                className: "platform",
                children: "Local AI runtime for Linux"
            }, void 0, false, {
                fileName: "[project]/components/AgentWordmark.jsx",
                lineNumber: 12,
                columnNumber: 7
            }, this),
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                className: "wordmark",
                children: [
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("h1", {
                        id: "hero-title",
                        children: "Quel"
                    }, void 0, false, {
                        fileName: "[project]/components/AgentWordmark.jsx",
                        lineNumber: 14,
                        columnNumber: 9
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                        className: "hero__mascots",
                        role: "group",
                        "aria-label": "Select a teammate",
                        children: agents.map(({ avatar, name, role }, index)=>/*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                className: `perch perch--${avatar}`,
                                "aria-pressed": selected === index,
                                "aria-label": `${name}, ${role}`,
                                onClick: ()=>setSelected(index),
                                children: /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$components$2f$GhostAvatars$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["GhostAvatar"], {
                                    name: avatar,
                                    size: 96
                                }, void 0, false, {
                                    fileName: "[project]/components/AgentWordmark.jsx",
                                    lineNumber: 24,
                                    columnNumber: 15
                                }, this)
                            }, avatar, false, {
                                fileName: "[project]/components/AgentWordmark.jsx",
                                lineNumber: 17,
                                columnNumber: 13
                            }, this))
                    }, void 0, false, {
                        fileName: "[project]/components/AgentWordmark.jsx",
                        lineNumber: 15,
                        columnNumber: 9
                    }, this)
                ]
            }, void 0, true, {
                fileName: "[project]/components/AgentWordmark.jsx",
                lineNumber: 13,
                columnNumber: 7
            }, this),
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("p", {
                className: "lede",
                children: "AI teammates that float on your desktop. Pick a mascot, give it skills, and run your team locally on 8 GB of RAM."
            }, void 0, false, {
                fileName: "[project]/components/AgentWordmark.jsx",
                lineNumber: 29,
                columnNumber: 7
            }, this),
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                className: "actions",
                children: [
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("a", {
                        className: "btn btn--primary",
                        href: "#demo",
                        children: [
                            "Try the desktop ",
                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                "aria-hidden": "true",
                                children: "↓"
                            }, void 0, false, {
                                fileName: "[project]/components/AgentWordmark.jsx",
                                lineNumber: 35,
                                columnNumber: 27
                            }, this)
                        ]
                    }, void 0, true, {
                        fileName: "[project]/components/AgentWordmark.jsx",
                        lineNumber: 34,
                        columnNumber: 9
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("a", {
                        className: "btn btn--ghost",
                        href: "/avatars",
                        children: "Meet the team"
                    }, void 0, false, {
                        fileName: "[project]/components/AgentWordmark.jsx",
                        lineNumber: 37,
                        columnNumber: 9
                    }, this)
                ]
            }, void 0, true, {
                fileName: "[project]/components/AgentWordmark.jsx",
                lineNumber: 33,
                columnNumber: 7
            }, this),
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                className: "team-preview",
                children: [
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                        className: "team-preview__caption",
                        "aria-live": "polite",
                        "aria-atomic": "true",
                        children: [
                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("strong", {
                                children: current.name
                            }, void 0, false, {
                                fileName: "[project]/components/AgentWordmark.jsx",
                                lineNumber: 41,
                                columnNumber: 11
                            }, this),
                            " · ",
                            current.role,
                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("p", {
                                children: current.description
                            }, void 0, false, {
                                fileName: "[project]/components/AgentWordmark.jsx",
                                lineNumber: 42,
                                columnNumber: 11
                            }, this)
                        ]
                    }, void 0, true, {
                        fileName: "[project]/components/AgentWordmark.jsx",
                        lineNumber: 40,
                        columnNumber: 9
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                        className: "team-preview__window",
                        "aria-hidden": "true",
                        children: agents.map(({ avatar }, index)=>/*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                                className: "team-preview__character",
                                "data-active": selected === index,
                                children: /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$components$2f$GhostAvatars$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["GhostAvatar"], {
                                    name: avatar,
                                    size: 236
                                }, void 0, false, {
                                    fileName: "[project]/components/AgentWordmark.jsx",
                                    lineNumber: 47,
                                    columnNumber: 15
                                }, this)
                            }, avatar, false, {
                                fileName: "[project]/components/AgentWordmark.jsx",
                                lineNumber: 46,
                                columnNumber: 13
                            }, this))
                    }, void 0, false, {
                        fileName: "[project]/components/AgentWordmark.jsx",
                        lineNumber: 44,
                        columnNumber: 9
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$components$2f$GhostAvatars$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["GhostStage"], {
                        showcase: true,
                        compact: true
                    }, void 0, false, {
                        fileName: "[project]/components/AgentWordmark.jsx",
                        lineNumber: 51,
                        columnNumber: 9
                    }, this)
                ]
            }, void 0, true, {
                fileName: "[project]/components/AgentWordmark.jsx",
                lineNumber: 39,
                columnNumber: 7
            }, this)
        ]
    }, void 0, true, {
        fileName: "[project]/components/AgentWordmark.jsx",
        lineNumber: 11,
        columnNumber: 5
    }, this);
}
}),"[project]/components/DesktopDemo.jsx [app-ssr] (ecmascript)",((__turbopack_context__) => {


__turbopack_context__.s([
    "default",
    ()=>DesktopDemo
]);
var __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__ = __turbopack_context__.i("[project]/node_modules/next/dist/server/route-modules/app-page/vendored/ssr/react-jsx-dev-runtime.js [app-ssr] (ecmascript)");
var __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$TeamChat$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__ = __turbopack_context__.i("[project]/components/TeamChat.jsx [app-ssr] (ecmascript)");
var __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$DesktopRail$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__ = __turbopack_context__.i("[project]/components/DesktopRail.jsx [app-ssr] (ecmascript)");
var __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$client$2f$image$2d$component$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__$3c$export__Image__as__default$3e$__ = __turbopack_context__.i("[project]/node_modules/next/dist/client/image-component.js [app-ssr] (ecmascript) <export Image as default>");
var __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__ = __turbopack_context__.i("[project]/node_modules/next/dist/server/route-modules/app-page/vendored/ssr/react.js [app-ssr] (ecmascript)");
var __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$GhostAvatars$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__ = __turbopack_context__.i("[project]/components/GhostAvatars.jsx [app-ssr] (ecmascript)");
var __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__ = __turbopack_context__.i("[project]/components/desktop.module.css [app-ssr] (css module)");
"use client";
;
;
;
;
;
;
;
const SKILLS = [
    {
        name: "Web research",
        description: "Compare sources and summarize findings.",
        task: "Compare two launch channels",
        result: "An email reaches existing users. A public demo reaches new developers. Send the email first to catch issues before the demo."
    },
    {
        name: "Code review",
        description: "Check a change for common mistakes.",
        task: "Review the signup form",
        result: "The form accepts blank names. Trim whitespace before saving and add a test for an empty submission."
    },
    {
        name: "Writing",
        description: "Turn rough notes into a clear draft.",
        task: "Write a release note",
        result: "Meet your desktop team. Pick a mascot, connect a skill, and drag your new teammate anywhere on the desktop."
    },
    {
        name: "Planning",
        description: "Break a goal into the next concrete steps.",
        task: "Plan a product demo",
        result: "1. Create a research agent.\n2. Connect Web research.\n3. Run a comparison and share the summary."
    }
];
const PLUGINS = [
    [
        "GitHub",
        "Review issues and pull requests."
    ],
    [
        "Calendar",
        "Read upcoming events."
    ],
    [
        "Local files",
        "Search documents in a selected folder."
    ]
];
const LOCATIONS = [
    [
        14,
        16
    ],
    [
        85,
        22
    ],
    [
        49,
        83
    ],
    [
        95,
        81
    ],
    [
        50,
        5
    ],
    [
        5,
        77
    ]
];
function FloatingAgent({ agent, active, status, open, move }) {
    const drag = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useRef"])(null);
    function start(event) {
        if (event.button !== 0 || !event.isPrimary) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        drag.current = {
            x: event.clientX,
            y: event.clientY,
            startX: agent.x,
            startY: agent.y,
            moved: false
        };
    }
    function reposition(event) {
        const origin = drag.current;
        if (!origin || !event.currentTarget.hasPointerCapture(event.pointerId)) return;
        if (!origin.moved && Math.hypot(event.clientX - origin.x, event.clientY - origin.y) < 5) return;
        origin.moved = true;
        const area = event.currentTarget.parentElement.getBoundingClientRect();
        move([
            origin.startX + (event.clientX - origin.x) * 100 / area.width,
            origin.startY + (event.clientY - origin.y) * 100 / area.height
        ]);
    }
    return /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
        className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].float,
        "aria-label": `Open ${agent.name}`,
        "aria-pressed": active,
        style: {
            left: agent.x + "%",
            top: agent.y + "%"
        },
        onPointerDown: start,
        onPointerMove: reposition,
        onPointerCancel: ()=>{
            drag.current = null;
        },
        onClick: (event)=>{
            if (!event.detail || !drag.current?.moved) open();
            drag.current = null;
        },
        onKeyDown: (event)=>{
            const steps = {
                ArrowUp: [
                    0,
                    -5
                ],
                ArrowDown: [
                    0,
                    5
                ],
                ArrowLeft: [
                    -5,
                    0
                ],
                ArrowRight: [
                    5,
                    0
                ]
            };
            const step = steps[event.key];
            if (!step) return;
            event.preventDefault();
            move([
                agent.x + step[0],
                agent.y + step[1]
            ]);
        },
        children: [
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$components$2f$GhostAvatars$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["GhostAvatar"], {
                name: agent.avatar,
                size: 90
            }, void 0, false, {
                fileName: "[project]/components/DesktopDemo.jsx",
                lineNumber: 59,
                columnNumber: 7
            }, this),
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                children: [
                    agent.name,
                    status && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("b", {
                        children: status
                    }, void 0, false, {
                        fileName: "[project]/components/DesktopDemo.jsx",
                        lineNumber: 60,
                        columnNumber: 36
                    }, this)
                ]
            }, void 0, true, {
                fileName: "[project]/components/DesktopDemo.jsx",
                lineNumber: 60,
                columnNumber: 7
            }, this)
        ]
    }, void 0, true, {
        fileName: "[project]/components/DesktopDemo.jsx",
        lineNumber: 44,
        columnNumber: 5
    }, this);
}
function AgentForm({ cast, save, cancel, names }) {
    const [avatar, setAvatar] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])("studio");
    const [error, setError] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])("");
    return /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("form", {
        className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].form,
        onSubmit: (event)=>{
            event.preventDefault();
            const fields = new FormData(event.currentTarget);
            const name = fields.get("name").trim();
            if (!name) return setError("Enter an agent name.");
            if (names.some((n)=>n.toLowerCase() === name.toLowerCase())) return setError("Choose a different name for this agent.");
            save({
                name,
                avatar,
                model: fields.get("model"),
                instructions: fields.get("instructions").trim(),
                skills: []
            });
        },
        children: [
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("h3", {
                children: "New agent"
            }, void 0, false, {
                fileName: "[project]/components/DesktopDemo.jsx",
                lineNumber: 77,
                columnNumber: 7
            }, this),
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("label", {
                children: [
                    "Name",
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("input", {
                        name: "name",
                        placeholder: "e.g. Nova",
                        maxLength: 24,
                        required: true
                    }, void 0, false, {
                        fileName: "[project]/components/DesktopDemo.jsx",
                        lineNumber: 78,
                        columnNumber: 18
                    }, this)
                ]
            }, void 0, true, {
                fileName: "[project]/components/DesktopDemo.jsx",
                lineNumber: 78,
                columnNumber: 7
            }, this),
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("fieldset", {
                children: [
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("legend", {
                        children: "Choose a mascot"
                    }, void 0, false, {
                        fileName: "[project]/components/DesktopDemo.jsx",
                        lineNumber: 79,
                        columnNumber: 17
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                        className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].choices,
                        children: cast.map((item)=>/*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                type: "button",
                                "aria-pressed": avatar === item.avatar,
                                onClick: ()=>setAvatar(item.avatar),
                                children: [
                                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$components$2f$GhostAvatars$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["GhostAvatar"], {
                                        name: item.avatar,
                                        size: 46
                                    }, void 0, false, {
                                        fileName: "[project]/components/DesktopDemo.jsx",
                                        lineNumber: 84,
                                        columnNumber: 15
                                    }, this),
                                    item.name
                                ]
                            }, item.avatar, true, {
                                fileName: "[project]/components/DesktopDemo.jsx",
                                lineNumber: 82,
                                columnNumber: 13
                            }, this))
                    }, void 0, false, {
                        fileName: "[project]/components/DesktopDemo.jsx",
                        lineNumber: 80,
                        columnNumber: 9
                    }, this)
                ]
            }, void 0, true, {
                fileName: "[project]/components/DesktopDemo.jsx",
                lineNumber: 79,
                columnNumber: 7
            }, this),
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("label", {
                children: [
                    "Instructions",
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("textarea", {
                        name: "instructions",
                        rows: 2,
                        maxLength: 180,
                        placeholder: "What should your agent do?"
                    }, void 0, false, {
                        fileName: "[project]/components/DesktopDemo.jsx",
                        lineNumber: 89,
                        columnNumber: 26
                    }, this)
                ]
            }, void 0, true, {
                fileName: "[project]/components/DesktopDemo.jsx",
                lineNumber: 89,
                columnNumber: 7
            }, this),
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("label", {
                children: [
                    "Model",
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("select", {
                        name: "model",
                        children: [
                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("option", {
                                children: "Ollama · Local"
                            }, void 0, false, {
                                fileName: "[project]/components/DesktopDemo.jsx",
                                lineNumber: 90,
                                columnNumber: 40
                            }, this),
                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("option", {
                                children: "Claude"
                            }, void 0, false, {
                                fileName: "[project]/components/DesktopDemo.jsx",
                                lineNumber: 90,
                                columnNumber: 71
                            }, this),
                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("option", {
                                children: "GPT"
                            }, void 0, false, {
                                fileName: "[project]/components/DesktopDemo.jsx",
                                lineNumber: 90,
                                columnNumber: 94
                            }, this),
                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("option", {
                                children: "Gemini"
                            }, void 0, false, {
                                fileName: "[project]/components/DesktopDemo.jsx",
                                lineNumber: 90,
                                columnNumber: 114
                            }, this)
                        ]
                    }, void 0, true, {
                        fileName: "[project]/components/DesktopDemo.jsx",
                        lineNumber: 90,
                        columnNumber: 19
                    }, this)
                ]
            }, void 0, true, {
                fileName: "[project]/components/DesktopDemo.jsx",
                lineNumber: 90,
                columnNumber: 7
            }, this),
            error && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("p", {
                role: "alert",
                children: error
            }, void 0, false, {
                fileName: "[project]/components/DesktopDemo.jsx",
                lineNumber: 91,
                columnNumber: 17
            }, this),
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].actions,
                children: [
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                        type: "button",
                        onClick: cancel,
                        children: "Cancel"
                    }, void 0, false, {
                        fileName: "[project]/components/DesktopDemo.jsx",
                        lineNumber: 92,
                        columnNumber: 39
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                        className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].primary,
                        children: "Create agent"
                    }, void 0, false, {
                        fileName: "[project]/components/DesktopDemo.jsx",
                        lineNumber: 92,
                        columnNumber: 93
                    }, this)
                ]
            }, void 0, true, {
                fileName: "[project]/components/DesktopDemo.jsx",
                lineNumber: 92,
                columnNumber: 7
            }, this)
        ]
    }, void 0, true, {
        fileName: "[project]/components/DesktopDemo.jsx",
        lineNumber: 69,
        columnNumber: 5
    }, this);
}
function DesktopDemo({ cast }) {
    const [agents, setAgents] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])(()=>cast.slice(0, 3).map((item, index)=>({
                ...item,
                slot: index,
                instructions: item.description,
                model: "Ollama · Local",
                skills: [
                    [
                        3
                    ],
                    [
                        0
                    ],
                    [
                        1
                    ]
                ][index],
                x: LOCATIONS[index][0],
                y: LOCATIONS[index][1]
            })));
    const [selected, select] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])(0);
    const [panel, show] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])("chat");
    const [skills, setSkills] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])(SKILLS);
    const [detail, setDetail] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])(null);
    const [error, setError] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])("");
    const [plugins, setPlugins] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])([]);
    const [labels, setLabels] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])(true);
    const current = agents[selected];
    const chat = (0, __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$TeamChat$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useChat"])(agents, skills, panel === "chat");
    function navigate(next) {
        setError("");
        setDetail(null);
        show(next);
    }
    function update(index, changes) {
        setAgents((team)=>team.map((agent, i)=>i === index ? {
                    ...agent,
                    ...changes
                } : agent));
    }
    function openAgent(index) {
        select(index);
        navigate("direct");
    }
    function saveSkill(event) {
        event.preventDefault();
        const fields = new FormData(event.currentTarget);
        const name = fields.get("name").trim();
        const description = fields.get("description").trim();
        if (!name || !description) return setError("Enter a name and description.");
        if (skills.some((item)=>item.name.toLowerCase() === name.toLowerCase())) return setError("This skill already exists.");
        setSkills([
            ...skills,
            {
                name,
                description,
                task: `Try ${name}`,
                result: `Sample workflow for ${name}\n1. Review the instructions.\n2. ${description}\n3. Return the result for review.`
            }
        ]);
        update(selected, {
            skills: [
                ...current.skills,
                skills.length
            ]
        });
        navigate("task");
    }
    return /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("section", {
        className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].desktop,
        id: "demo",
        "aria-label": "Interactive desktop demo",
        onKeyDown: (event)=>{
            if (event.key === "Escape") navigate(null);
        },
        children: [
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].bar,
                children: [
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$client$2f$image$2d$component$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__$3c$export__Image__as__default$3e$__["default"], {
                        src: "/quel.svg",
                        alt: "",
                        width: 21,
                        height: 21,
                        unoptimized: true
                    }, void 0, false, {
                        fileName: "[project]/components/DesktopDemo.jsx",
                        lineNumber: 143,
                        columnNumber: 9
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("h2", {
                        children: "Quel desktop"
                    }, void 0, false, {
                        fileName: "[project]/components/DesktopDemo.jsx",
                        lineNumber: 144,
                        columnNumber: 9
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                        children: "Interactive demo"
                    }, void 0, false, {
                        fileName: "[project]/components/DesktopDemo.jsx",
                        lineNumber: 144,
                        columnNumber: 30
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                        onClick: ()=>navigate(panel ? null : "chat"),
                        "aria-expanded": !!panel,
                        children: panel ? "Hide panel" : "Show panel"
                    }, void 0, false, {
                        fileName: "[project]/components/DesktopDemo.jsx",
                        lineNumber: 145,
                        columnNumber: 9
                    }, this)
                ]
            }, void 0, true, {
                fileName: "[project]/components/DesktopDemo.jsx",
                lineNumber: 142,
                columnNumber: 7
            }, this),
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].workspace,
                "data-open": !!panel,
                children: [
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$components$2f$DesktopRail$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["default"], {
                        panel: panel,
                        navigate: navigate
                    }, void 0, false, {
                        fileName: "[project]/components/DesktopDemo.jsx",
                        lineNumber: 150,
                        columnNumber: 9
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                        ref: chat.panelRef,
                        className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].panel + " " + __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].chat,
                        hidden: panel !== "chat",
                        children: panel === "chat" && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$components$2f$TeamChat$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["default"], {
                            chat: chat,
                            agents: agents,
                            navigate: navigate
                        }, void 0, false, {
                            fileName: "[project]/components/DesktopDemo.jsx",
                            lineNumber: 152,
                            columnNumber: 32
                        }, this)
                    }, void 0, false, {
                        fileName: "[project]/components/DesktopDemo.jsx",
                        lineNumber: 151,
                        columnNumber: 9
                    }, this),
                    agents.map((agent, index)=>/*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$components$2f$TeamChat$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["DirectChat"], {
                            agent: agent,
                            teamAgents: agents,
                            skills: skills,
                            navigate: navigate,
                            active: panel === "direct" && selected === index
                        }, agent.name, false, {
                            fileName: "[project]/components/DesktopDemo.jsx",
                            lineNumber: 155,
                            columnNumber: 11
                        }, this)),
                    panel && panel !== "chat" && panel !== "direct" && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                        className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].panel,
                        children: /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                            className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].content,
                            children: [
                                panel === "plugins" && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["Fragment"], {
                                    children: [
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("h3", {
                                            children: "Plugins"
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 161,
                                            columnNumber: 15
                                        }, this),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("p", {
                                            children: "Try connecting tools in this demo workspace."
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 162,
                                            columnNumber: 15
                                        }, this),
                                        PLUGINS.map(([name, description])=>{
                                            const connected = plugins.includes(name);
                                            return /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                                className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].row,
                                                "aria-pressed": connected,
                                                onClick: ()=>setPlugins(connected ? plugins.filter((item)=>item !== name) : [
                                                        ...plugins,
                                                        name
                                                    ]),
                                                children: [
                                                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                                        children: [
                                                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("strong", {
                                                                children: name
                                                            }, void 0, false, {
                                                                fileName: "[project]/components/DesktopDemo.jsx",
                                                                lineNumber: 168,
                                                                columnNumber: 27
                                                            }, this),
                                                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("small", {
                                                                children: description
                                                            }, void 0, false, {
                                                                fileName: "[project]/components/DesktopDemo.jsx",
                                                                lineNumber: 168,
                                                                columnNumber: 50
                                                            }, this)
                                                        ]
                                                    }, void 0, true, {
                                                        fileName: "[project]/components/DesktopDemo.jsx",
                                                        lineNumber: 168,
                                                        columnNumber: 21
                                                    }, this),
                                                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                                        children: connected ? "Disconnect" : "Connect"
                                                    }, void 0, false, {
                                                        fileName: "[project]/components/DesktopDemo.jsx",
                                                        lineNumber: 169,
                                                        columnNumber: 21
                                                    }, this)
                                                ]
                                            }, name, true, {
                                                fileName: "[project]/components/DesktopDemo.jsx",
                                                lineNumber: 166,
                                                columnNumber: 19
                                            }, this);
                                        })
                                    ]
                                }, void 0, true, {
                                    fileName: "[project]/components/DesktopDemo.jsx",
                                    lineNumber: 160,
                                    columnNumber: 37
                                }, this),
                                panel === "providers" && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["Fragment"], {
                                    children: [
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("h3", {
                                            children: "Providers and quota"
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 175,
                                            columnNumber: 15
                                        }, this),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("p", {
                                            children: [
                                                "Demo usage · choose a model for ",
                                                current.name
                                            ]
                                        }, void 0, true, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 176,
                                            columnNumber: 15
                                        }, this),
                                        [
                                            "Ollama · Local",
                                            "Claude",
                                            "GPT",
                                            "Gemini"
                                        ].map((model, index)=>/*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                                className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].row,
                                                "aria-pressed": current.model === model,
                                                onClick: ()=>update(selected, {
                                                        model
                                                    }),
                                                children: [
                                                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                                        children: [
                                                            model,
                                                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("small", {
                                                                children: [
                                                                    "Local compute",
                                                                    "24% used",
                                                                    "12% used",
                                                                    "8% used"
                                                                ][index]
                                                            }, void 0, false, {
                                                                fileName: "[project]/components/DesktopDemo.jsx",
                                                                lineNumber: 180,
                                                                columnNumber: 32
                                                            }, this)
                                                        ]
                                                    }, void 0, true, {
                                                        fileName: "[project]/components/DesktopDemo.jsx",
                                                        lineNumber: 180,
                                                        columnNumber: 19
                                                    }, this),
                                                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                                        children: current.model === model ? "✓ Selected" : "Select"
                                                    }, void 0, false, {
                                                        fileName: "[project]/components/DesktopDemo.jsx",
                                                        lineNumber: 181,
                                                        columnNumber: 19
                                                    }, this)
                                                ]
                                            }, model, true, {
                                                fileName: "[project]/components/DesktopDemo.jsx",
                                                lineNumber: 178,
                                                columnNumber: 17
                                            }, this))
                                    ]
                                }, void 0, true, {
                                    fileName: "[project]/components/DesktopDemo.jsx",
                                    lineNumber: 174,
                                    columnNumber: 39
                                }, this),
                                panel === "social" && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["Fragment"], {
                                    children: [
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("h3", {
                                            children: "Social Hub"
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 186,
                                            columnNumber: 15
                                        }, this),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("p", {
                                            children: [
                                                "Try a shared workflow with ",
                                                current.name,
                                                "."
                                            ]
                                        }, void 0, true, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 187,
                                            columnNumber: 15
                                        }, this),
                                        SKILLS.map((skill, index)=>/*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                                className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].row,
                                                onClick: ()=>{
                                                    update(selected, {
                                                        skills: [
                                                            ...new Set([
                                                                ...current.skills,
                                                                index
                                                            ])
                                                        ],
                                                        output: skill.result
                                                    });
                                                    navigate("task");
                                                },
                                                children: [
                                                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                                        children: [
                                                            skill.task,
                                                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("small", {
                                                                children: skill.name
                                                            }, void 0, false, {
                                                                fileName: "[project]/components/DesktopDemo.jsx",
                                                                lineNumber: 193,
                                                                columnNumber: 37
                                                            }, this)
                                                        ]
                                                    }, void 0, true, {
                                                        fileName: "[project]/components/DesktopDemo.jsx",
                                                        lineNumber: 193,
                                                        columnNumber: 19
                                                    }, this),
                                                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                                        children: "Try →"
                                                    }, void 0, false, {
                                                        fileName: "[project]/components/DesktopDemo.jsx",
                                                        lineNumber: 193,
                                                        columnNumber: 71
                                                    }, this)
                                                ]
                                            }, skill.name, true, {
                                                fileName: "[project]/components/DesktopDemo.jsx",
                                                lineNumber: 189,
                                                columnNumber: 17
                                            }, this))
                                    ]
                                }, void 0, true, {
                                    fileName: "[project]/components/DesktopDemo.jsx",
                                    lineNumber: 185,
                                    columnNumber: 36
                                }, this),
                                panel === "settings" && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["Fragment"], {
                                    children: [
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("h3", {
                                            children: "Settings"
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 198,
                                            columnNumber: 15
                                        }, this),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                            className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].row,
                                            role: "switch",
                                            "aria-checked": labels,
                                            onClick: ()=>setLabels(!labels),
                                            children: [
                                                /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                                    children: "Desktop agent names"
                                                }, void 0, false, {
                                                    fileName: "[project]/components/DesktopDemo.jsx",
                                                    lineNumber: 200,
                                                    columnNumber: 17
                                                }, this),
                                                /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                                    children: labels ? "On" : "Off"
                                                }, void 0, false, {
                                                    fileName: "[project]/components/DesktopDemo.jsx",
                                                    lineNumber: 200,
                                                    columnNumber: 49
                                                }, this)
                                            ]
                                        }, void 0, true, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 199,
                                            columnNumber: 15
                                        }, this),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                            onClick: ()=>setAgents(agents.map((agent)=>({
                                                        ...agent,
                                                        x: LOCATIONS[agent.slot][0],
                                                        y: LOCATIONS[agent.slot][1]
                                                    }))),
                                            children: "Reset agent positions"
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 202,
                                            columnNumber: 15
                                        }, this)
                                    ]
                                }, void 0, true, {
                                    fileName: "[project]/components/DesktopDemo.jsx",
                                    lineNumber: 197,
                                    columnNumber: 38
                                }, this),
                                panel === "about" && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["Fragment"], {
                                    children: [
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("h3", {
                                            children: "About Quel"
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 207,
                                            columnNumber: 15
                                        }, this),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("p", {
                                            children: "Quel brings AI agents to your Linux desktop. This interactive preview simulates tasks and connections in the browser. Refresh to reset your workspace."
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 208,
                                            columnNumber: 15
                                        }, this),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("a", {
                                            href: "/avatars",
                                            children: "Meet the mascots ↗"
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 209,
                                            columnNumber: 15
                                        }, this)
                                    ]
                                }, void 0, true, {
                                    fileName: "[project]/components/DesktopDemo.jsx",
                                    lineNumber: 206,
                                    columnNumber: 35
                                }, this),
                                panel === "agents" && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["Fragment"], {
                                    children: [
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("h3", {
                                            children: "Agent bar"
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 212,
                                            columnNumber: 15
                                        }, this),
                                        agents.map((agent, index)=>/*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                                className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].row + " " + __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].member,
                                                onClick: ()=>openAgent(index),
                                                children: [
                                                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$components$2f$GhostAvatars$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["GhostAvatar"], {
                                                        name: agent.avatar,
                                                        size: 43
                                                    }, void 0, false, {
                                                        fileName: "[project]/components/DesktopDemo.jsx",
                                                        lineNumber: 215,
                                                        columnNumber: 19
                                                    }, this),
                                                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                                        children: [
                                                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("strong", {
                                                                children: agent.name
                                                            }, void 0, false, {
                                                                fileName: "[project]/components/DesktopDemo.jsx",
                                                                lineNumber: 216,
                                                                columnNumber: 25
                                                            }, this),
                                                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("small", {
                                                                children: agent.role || agent.model
                                                            }, void 0, false, {
                                                                fileName: "[project]/components/DesktopDemo.jsx",
                                                                lineNumber: 216,
                                                                columnNumber: 54
                                                            }, this)
                                                        ]
                                                    }, void 0, true, {
                                                        fileName: "[project]/components/DesktopDemo.jsx",
                                                        lineNumber: 216,
                                                        columnNumber: 19
                                                    }, this),
                                                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                                        "aria-hidden": "true",
                                                        children: "›"
                                                    }, void 0, false, {
                                                        fileName: "[project]/components/DesktopDemo.jsx",
                                                        lineNumber: 217,
                                                        columnNumber: 19
                                                    }, this)
                                                ]
                                            }, agent.name, true, {
                                                fileName: "[project]/components/DesktopDemo.jsx",
                                                lineNumber: 214,
                                                columnNumber: 17
                                            }, this)),
                                        agents.length < LOCATIONS.length ? /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                            className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].primary,
                                            onClick: ()=>navigate("create"),
                                            children: "+ New agent"
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 221,
                                            columnNumber: 17
                                        }, this) : /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("p", {
                                            children: "All six demo slots are in use. Select a custom agent to remove it."
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 222,
                                            columnNumber: 17
                                        }, this)
                                    ]
                                }, void 0, true, {
                                    fileName: "[project]/components/DesktopDemo.jsx",
                                    lineNumber: 211,
                                    columnNumber: 36
                                }, this),
                                panel === "create" && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(AgentForm, {
                                    cast: cast,
                                    names: agents.map((agent)=>agent.name),
                                    cancel: ()=>navigate("agents"),
                                    save: (agent)=>{
                                        const slot = LOCATIONS.findIndex((_, i)=>!agents.some((agent)=>agent.slot === i));
                                        const [x, y] = LOCATIONS[slot];
                                        setAgents([
                                            ...agents,
                                            {
                                                ...agent,
                                                slot,
                                                x,
                                                y
                                            }
                                        ]);
                                        select(agents.length);
                                        navigate("skills");
                                    }
                                }, void 0, false, {
                                    fileName: "[project]/components/DesktopDemo.jsx",
                                    lineNumber: 224,
                                    columnNumber: 36
                                }, this),
                                (panel === "task" || panel === "skills") && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("label", {
                                    className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].target,
                                    children: [
                                        "Agent",
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("select", {
                                            value: selected,
                                            onChange: (event)=>{
                                                select(Number(event.target.value));
                                                setDetail(null);
                                            },
                                            children: agents.map((agent, index)=>/*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("option", {
                                                    value: index,
                                                    children: agent.name
                                                }, agent.name, false, {
                                                    fileName: "[project]/components/DesktopDemo.jsx",
                                                    lineNumber: 234,
                                                    columnNumber: 47
                                                }, this))
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 233,
                                            columnNumber: 20
                                        }, this)
                                    ]
                                }, void 0, true, {
                                    fileName: "[project]/components/DesktopDemo.jsx",
                                    lineNumber: 232,
                                    columnNumber: 58
                                }, this),
                                panel === "skills" && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["Fragment"], {
                                    children: [
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("h3", {
                                            children: "Skills"
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 238,
                                            columnNumber: 15
                                        }, this),
                                        skills.map((skill, index)=>{
                                            const connected = current.skills.includes(index);
                                            return /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                                                className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].skill,
                                                children: [
                                                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                                        className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].row,
                                                        "aria-expanded": detail === index,
                                                        onClick: ()=>setDetail(detail === index ? null : index),
                                                        children: [
                                                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                                                children: [
                                                                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("strong", {
                                                                        children: skill.name
                                                                    }, void 0, false, {
                                                                        fileName: "[project]/components/DesktopDemo.jsx",
                                                                        lineNumber: 244,
                                                                        columnNumber: 27
                                                                    }, this),
                                                                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("small", {
                                                                        children: skill.description
                                                                    }, void 0, false, {
                                                                        fileName: "[project]/components/DesktopDemo.jsx",
                                                                        lineNumber: 244,
                                                                        columnNumber: 56
                                                                    }, this)
                                                                ]
                                                            }, void 0, true, {
                                                                fileName: "[project]/components/DesktopDemo.jsx",
                                                                lineNumber: 244,
                                                                columnNumber: 21
                                                            }, this),
                                                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                                                children: connected ? "✓ Added" : "+"
                                                            }, void 0, false, {
                                                                fileName: "[project]/components/DesktopDemo.jsx",
                                                                lineNumber: 245,
                                                                columnNumber: 21
                                                            }, this)
                                                        ]
                                                    }, void 0, true, {
                                                        fileName: "[project]/components/DesktopDemo.jsx",
                                                        lineNumber: 242,
                                                        columnNumber: 19
                                                    }, this),
                                                    detail === index && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                                                        className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].detail,
                                                        children: [
                                                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("p", {
                                                                children: [
                                                                    "Sample task · ",
                                                                    skill.task
                                                                ]
                                                            }, void 0, true, {
                                                                fileName: "[project]/components/DesktopDemo.jsx",
                                                                lineNumber: 248,
                                                                columnNumber: 21
                                                            }, this),
                                                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                                                onClick: ()=>{
                                                                    update(selected, {
                                                                        skills: connected ? current.skills.filter((id)=>id !== index) : [
                                                                            ...current.skills,
                                                                            index
                                                                        ],
                                                                        output: null
                                                                    });
                                                                    setDetail(null);
                                                                },
                                                                children: [
                                                                    connected ? "Disconnect" : "Connect",
                                                                    " ",
                                                                    skill.name
                                                                ]
                                                            }, void 0, true, {
                                                                fileName: "[project]/components/DesktopDemo.jsx",
                                                                lineNumber: 249,
                                                                columnNumber: 21
                                                            }, this)
                                                        ]
                                                    }, void 0, true, {
                                                        fileName: "[project]/components/DesktopDemo.jsx",
                                                        lineNumber: 247,
                                                        columnNumber: 40
                                                    }, this)
                                                ]
                                            }, skill.name, true, {
                                                fileName: "[project]/components/DesktopDemo.jsx",
                                                lineNumber: 241,
                                                columnNumber: 24
                                            }, this);
                                        }),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                                            className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].actions,
                                            children: [
                                                /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                                    onClick: ()=>navigate("new-skill"),
                                                    children: "+ New skill"
                                                }, void 0, false, {
                                                    fileName: "[project]/components/DesktopDemo.jsx",
                                                    lineNumber: 257,
                                                    columnNumber: 17
                                                }, this),
                                                /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                                    className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].primary,
                                                    onClick: ()=>navigate("task"),
                                                    children: "Try a task →"
                                                }, void 0, false, {
                                                    fileName: "[project]/components/DesktopDemo.jsx",
                                                    lineNumber: 258,
                                                    columnNumber: 17
                                                }, this)
                                            ]
                                        }, void 0, true, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 256,
                                            columnNumber: 15
                                        }, this)
                                    ]
                                }, void 0, true, {
                                    fileName: "[project]/components/DesktopDemo.jsx",
                                    lineNumber: 237,
                                    columnNumber: 36
                                }, this),
                                panel === "new-skill" && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("form", {
                                    className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].form,
                                    onSubmit: saveSkill,
                                    children: [
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("h3", {
                                            children: [
                                                "New skill for ",
                                                current.name
                                            ]
                                        }, void 0, true, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 262,
                                            columnNumber: 15
                                        }, this),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("label", {
                                            children: [
                                                "Name",
                                                /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("input", {
                                                    name: "name",
                                                    required: true,
                                                    maxLength: 32,
                                                    placeholder: "e.g. Summarize notes"
                                                }, void 0, false, {
                                                    fileName: "[project]/components/DesktopDemo.jsx",
                                                    lineNumber: 263,
                                                    columnNumber: 26
                                                }, this)
                                            ]
                                        }, void 0, true, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 263,
                                            columnNumber: 15
                                        }, this),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("label", {
                                            children: [
                                                "Description",
                                                /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("textarea", {
                                                    name: "description",
                                                    required: true,
                                                    maxLength: 160,
                                                    rows: 3,
                                                    placeholder: "What should this skill do?"
                                                }, void 0, false, {
                                                    fileName: "[project]/components/DesktopDemo.jsx",
                                                    lineNumber: 264,
                                                    columnNumber: 33
                                                }, this)
                                            ]
                                        }, void 0, true, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 264,
                                            columnNumber: 15
                                        }, this),
                                        error && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("p", {
                                            role: "alert",
                                            children: error
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 265,
                                            columnNumber: 25
                                        }, this),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                                            className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].actions,
                                            children: [
                                                /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                                    type: "button",
                                                    onClick: ()=>navigate("skills"),
                                                    children: "Cancel"
                                                }, void 0, false, {
                                                    fileName: "[project]/components/DesktopDemo.jsx",
                                                    lineNumber: 267,
                                                    columnNumber: 17
                                                }, this),
                                                /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                                    className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].primary,
                                                    children: "Create & connect"
                                                }, void 0, false, {
                                                    fileName: "[project]/components/DesktopDemo.jsx",
                                                    lineNumber: 268,
                                                    columnNumber: 17
                                                }, this)
                                            ]
                                        }, void 0, true, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 266,
                                            columnNumber: 15
                                        }, this)
                                    ]
                                }, void 0, true, {
                                    fileName: "[project]/components/DesktopDemo.jsx",
                                    lineNumber: 261,
                                    columnNumber: 39
                                }, this),
                                panel === "task" && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["Fragment"], {
                                    children: [
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                            className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].back,
                                            onClick: ()=>navigate("agents"),
                                            children: "← Agent bar"
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 272,
                                            columnNumber: 15
                                        }, this),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("small", {
                                            children: current.model
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 273,
                                            columnNumber: 15
                                        }, this),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                            onClick: ()=>navigate("direct"),
                                            children: [
                                                "Message ",
                                                current.name
                                            ]
                                        }, void 0, true, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 274,
                                            columnNumber: 15
                                        }, this),
                                        current.instructions && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("p", {
                                            children: current.instructions
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 275,
                                            columnNumber: 40
                                        }, this),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("h4", {
                                            children: "Sample tasks"
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 276,
                                            columnNumber: 15
                                        }, this),
                                        !current.skills.length && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("p", {
                                            children: [
                                                "Connect a skill to give ",
                                                current.name,
                                                " a task."
                                            ]
                                        }, void 0, true, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 277,
                                            columnNumber: 42
                                        }, this),
                                        current.skills.map((id)=>/*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                                className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].row,
                                                onClick: ()=>update(selected, {
                                                        output: skills[id].result
                                                    }),
                                                children: [
                                                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                                        children: skills[id].task
                                                    }, void 0, false, {
                                                        fileName: "[project]/components/DesktopDemo.jsx",
                                                        lineNumber: 280,
                                                        columnNumber: 19
                                                    }, this),
                                                    " ↗"
                                                ]
                                            }, id, true, {
                                                fileName: "[project]/components/DesktopDemo.jsx",
                                                lineNumber: 279,
                                                columnNumber: 17
                                            }, this)),
                                        current.output && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                                            className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].output,
                                            role: "status",
                                            children: [
                                                /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("strong", {
                                                    children: "Sample output"
                                                }, void 0, false, {
                                                    fileName: "[project]/components/DesktopDemo.jsx",
                                                    lineNumber: 283,
                                                    columnNumber: 79
                                                }, this),
                                                /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("p", {
                                                    children: current.output
                                                }, void 0, false, {
                                                    fileName: "[project]/components/DesktopDemo.jsx",
                                                    lineNumber: 283,
                                                    columnNumber: 109
                                                }, this)
                                            ]
                                        }, void 0, true, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 283,
                                            columnNumber: 34
                                        }, this),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                            className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].primary,
                                            onClick: ()=>navigate("skills"),
                                            children: "Manage skills"
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 284,
                                            columnNumber: 15
                                        }, this),
                                        !current.role && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                            onClick: ()=>{
                                                setAgents(agents.filter((_, index)=>index !== selected));
                                                select(0);
                                                navigate("agents");
                                            },
                                            children: "Remove agent"
                                        }, void 0, false, {
                                            fileName: "[project]/components/DesktopDemo.jsx",
                                            lineNumber: 285,
                                            columnNumber: 33
                                        }, this)
                                    ]
                                }, void 0, true, {
                                    fileName: "[project]/components/DesktopDemo.jsx",
                                    lineNumber: 271,
                                    columnNumber: 34
                                }, this)
                            ]
                        }, panel, true, {
                            fileName: "[project]/components/DesktopDemo.jsx",
                            lineNumber: 159,
                            columnNumber: 11
                        }, this)
                    }, void 0, false, {
                        fileName: "[project]/components/DesktopDemo.jsx",
                        lineNumber: 158,
                        columnNumber: 61
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                        className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].field,
                        "data-labels": labels,
                        children: [
                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                                className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].bounds,
                                children: agents.map((agent, index)=>/*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(FloatingAgent, {
                                        agent: agent,
                                        active: panel === "chat" ? !!chat.statusFor(agent) : selected === index,
                                        status: chat.statusFor(agent),
                                        open: ()=>openAgent(index),
                                        move: ([x, y])=>update(index, {
                                                x: Math.max(0, Math.min(100, x)),
                                                y: Math.max(0, Math.min(100, y))
                                            })
                                    }, agent.name, false, {
                                        fileName: "[project]/components/DesktopDemo.jsx",
                                        lineNumber: 296,
                                        columnNumber: 15
                                    }, this))
                            }, void 0, false, {
                                fileName: "[project]/components/DesktopDemo.jsx",
                                lineNumber: 294,
                                columnNumber: 11
                            }, this),
                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].hint,
                                children: panel === "chat" ? "Use @ to bring agents into the chat" : "Drag an agent or select one to try a task"
                            }, void 0, false, {
                                fileName: "[project]/components/DesktopDemo.jsx",
                                lineNumber: 302,
                                columnNumber: 11
                            }, this)
                        ]
                    }, void 0, true, {
                        fileName: "[project]/components/DesktopDemo.jsx",
                        lineNumber: 293,
                        columnNumber: 9
                    }, this)
                ]
            }, void 0, true, {
                fileName: "[project]/components/DesktopDemo.jsx",
                lineNumber: 149,
                columnNumber: 7
            }, this)
        ]
    }, void 0, true, {
        fileName: "[project]/components/DesktopDemo.jsx",
        lineNumber: 140,
        columnNumber: 5
    }, this);
}
}),"[project]/components/DesktopRail.jsx [app-ssr] (ecmascript)",((__turbopack_context__) => {


__turbopack_context__.s([
    "default",
    ()=>DesktopRail
]);
var __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__ = __turbopack_context__.i("[project]/node_modules/next/dist/server/route-modules/app-page/vendored/ssr/react-jsx-dev-runtime.js [app-ssr] (ecmascript)");
var __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__ = __turbopack_context__.i("[project]/components/desktop.module.css [app-ssr] (css module)");
;
;
const destinations = [
    [
        "chat",
        "Team chat",
        "M6 4h12a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3h-8l-6 4v-5a3 3 0 0 1-1-2V7a3 3 0 0 1 3-3ZM8 9h8m-8 4h5"
    ],
    [
        "agents",
        "Agent bar",
        "M12 3v4M9 3h3M5 7h14q2 0 2 2v9q0 2-2 2H5q-2 0-2-2V9q0-2 2-2ZM8 12v3m8-3v3M1 12v3m22-3v3"
    ],
    [
        "plugins",
        "Plugins",
        "m14 4 6 6m-4-4 3-3m-1 5 3-3M9 9l6 6-4 4a4.24 4.24 0 0 1-6-6l4-4Zm-2 2 2-2m2 6 2-2M5 19l-3 3"
    ],
    [
        "skills",
        "Skills",
        "M10 4c1 7 2 8 8 9-6 1-7 2-8 8-1-6-2-7-8-8 6-1 7-2 8-9Zm9-2v6m-3-3h6"
    ],
    [
        "providers",
        "Providers and quota",
        "M3 18a10 10 0 1 1 18 0M12 15l5-6M5 13h1m6-8v1m6 7h1M10 16a2 2 0 1 0 4 0 2 2 0 1 0-4 0"
    ],
    [
        "social",
        "Social Hub",
        "M3 20v-2a5 5 0 0 1 5-5h3a5 5 0 0 1 5 5v2M6 7a3.5 3.5 0 1 0 7 0 3.5 3.5 0 1 0-7 0M17 4a3.5 3.5 0 0 1 0 7m1 3q4 1 4 6"
    ],
    [
        "settings",
        "Settings",
        "M3 7h4m4 0h10M3 17h10m4 0h4M7 7a2 2 0 1 0 4 0 2 2 0 1 0-4 0m6 10a2 2 0 1 0 4 0 2 2 0 1 0-4 0"
    ],
    [
        "about",
        "About",
        "M12 21a9 9 0 1 0 0-18 9 9 0 1 0 0 18Zm0-10v5m0-9v.5"
    ]
];
function DesktopRail({ panel, navigate }) {
    const active = {
        direct: "chat",
        create: "agents",
        task: "agents",
        "new-skill": "skills"
    }[panel] ?? panel;
    return /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("nav", {
        className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].rail,
        "aria-label": "Desktop panel",
        children: destinations.map(([id, label, path])=>/*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                type: "button",
                "aria-label": label,
                "aria-pressed": active === id,
                onClick: ()=>navigate(id === panel ? null : id),
                children: [
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("svg", {
                        width: "20",
                        height: "20",
                        viewBox: "0 0 24 24",
                        fill: "none",
                        stroke: "currentColor",
                        strokeWidth: "1.75",
                        strokeLinecap: "round",
                        strokeLinejoin: "round",
                        "aria-hidden": "true",
                        children: /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("path", {
                            d: path
                        }, void 0, false, {
                            fileName: "[project]/components/DesktopRail.jsx",
                            lineNumber: 23,
                            columnNumber: 13
                        }, this)
                    }, void 0, false, {
                        fileName: "[project]/components/DesktopRail.jsx",
                        lineNumber: 21,
                        columnNumber: 11
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                        "aria-hidden": "true",
                        children: label
                    }, void 0, false, {
                        fileName: "[project]/components/DesktopRail.jsx",
                        lineNumber: 25,
                        columnNumber: 11
                    }, this)
                ]
            }, id, true, {
                fileName: "[project]/components/DesktopRail.jsx",
                lineNumber: 19,
                columnNumber: 9
            }, this))
    }, void 0, false, {
        fileName: "[project]/components/DesktopRail.jsx",
        lineNumber: 17,
        columnNumber: 5
    }, this);
}
}),"[project]/components/GhostAvatars.jsx [app-ssr] (ecmascript)",((__turbopack_context__) => {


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
const WOOL = {
    ghost: "#ffbf55",
    core: "#ffbd4e",
    scout: "#9bdad2",
    builder: "#bdadf5",
    studio: "#ff9f8b"
};
function GhostAvatar({ name = "ghost", size, className = "" }) {
    const resolution = size > 30 ? 320 : 64;
    return /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
        className: `ghost-avatar ${className}`,
        "data-small": size <= 30 ? "" : undefined,
        style: {
            "--wool": WOOL[name],
            "--avatar-size": `${size}px`
        },
        "aria-hidden": "true",
        children: [
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("canvas", {
                width: resolution,
                height: resolution,
                "data-ghost": name
            }, void 0, false, {
                fileName: "[project]/components/GhostAvatars.jsx",
                lineNumber: 17,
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
                        lineNumber: 19,
                        columnNumber: 9
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                        className: "ghost-avatar__eyes"
                    }, void 0, false, {
                        fileName: "[project]/components/GhostAvatars.jsx",
                        lineNumber: 20,
                        columnNumber: 9
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                        className: "ghost-avatar__smile"
                    }, void 0, false, {
                        fileName: "[project]/components/GhostAvatars.jsx",
                        lineNumber: 21,
                        columnNumber: 9
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                        className: "ghost-avatar__prop"
                    }, void 0, false, {
                        fileName: "[project]/components/GhostAvatars.jsx",
                        lineNumber: 22,
                        columnNumber: 9
                    }, this)
                ]
            }, void 0, true, {
                fileName: "[project]/components/GhostAvatars.jsx",
                lineNumber: 18,
                columnNumber: 7
            }, this)
        ]
    }, void 0, true, {
        fileName: "[project]/components/GhostAvatars.jsx",
        lineNumber: 16,
        columnNumber: 5
    }, this);
}
function GhostStage({ showcase = false, compact = false }) {
    const stage = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useRef"])(null);
    const control = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useRef"])(null);
    const [available, setAvailable] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])(false);
    const [paused, setPaused] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])(false);
    (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useEffect"])(()=>{
        const hero = stage.current?.closest(".hero");
        if (!hero) return;
        const animatedRegions = hero.querySelectorAll(".hero__mascots, .team-preview, .agent-roster, #demo");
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
            let targets = [];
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
            renderer.setSize(320, 320, false);
            renderer.setClearColor(0x000000, 0);
            renderer.toneMapping = THREE.ACESFilmicToneMapping;
            // Render each role once and copy it to the roster and runtime canvases.
            const views = new Map();
            function collectSurfaces() {
                targets = [
                    ...hero.querySelectorAll("canvas[data-ghost]")
                ];
                views.forEach((view)=>{
                    view.surfaces.length = 0;
                });
                for (const canvas of targets){
                    const context = canvas.getContext("2d");
                    if (!context) continue;
                    const key = canvas.dataset.ghost;
                    if (!views.has(key)) {
                        views.set(key, {
                            model: models.ghost(key, WOOL[key]),
                            button: canvas.closest(".perch"),
                            blinkOffset: views.size * 0.47,
                            surfaces: []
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
                for (const eye of eyes)eye.scale.y = 0.11 * (1 - blink * 0.91);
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
            // The desktop mounts new canvases as agents are created and panels change.
            const panels = new MutationObserver(()=>{
                collectSurfaces();
                if (!lost && !frame) views.forEach((view)=>draw(view, motion.matches ? 0 : elapsed));
            });
            const desktop = hero.querySelector("#demo");
            if (desktop) panels.observe(desktop, {
                childList: true,
                subtree: true
            });
            dispose = ()=>{
                panels.disconnect();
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
        showcase,
        compact
    ]);
    return /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
        className: "ghost-motion",
        ref: stage,
        children: available && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
            type: "button",
            "aria-label": paused ? "Play avatar animation" : "Pause avatar animation",
            onClick: ()=>{
                const nextPaused = !paused;
                control.current?.(nextPaused);
                setPaused(nextPaused);
            },
            children: compact ? paused ? "▶" : "Ⅱ" : paused ? "Play avatar animation" : "Pause avatar animation"
        }, void 0, false, {
            fileName: "[project]/components/GhostAvatars.jsx",
            lineNumber: 234,
            columnNumber: 9
        }, this)
    }, void 0, false, {
        fileName: "[project]/components/GhostAvatars.jsx",
        lineNumber: 232,
        columnNumber: 5
    }, this);
}
}),"[project]/components/TeamChat.jsx [app-ssr] (ecmascript)",((__turbopack_context__) => {


__turbopack_context__.s([
    "DirectChat",
    ()=>DirectChat,
    "default",
    ()=>TeamChat,
    "useChat",
    ()=>useChat
]);
var __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__ = __turbopack_context__.i("[project]/node_modules/next/dist/server/route-modules/app-page/vendored/ssr/react-jsx-dev-runtime.js [app-ssr] (ecmascript)");
var __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__ = __turbopack_context__.i("[project]/node_modules/next/dist/server/route-modules/app-page/vendored/ssr/react.js [app-ssr] (ecmascript)");
var __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$GhostAvatars$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__ = __turbopack_context__.i("[project]/components/GhostAvatars.jsx [app-ssr] (ecmascript)");
var __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__ = __turbopack_context__.i("[project]/components/desktop.module.css [app-ssr] (css module)");
"use client";
;
;
;
;
function launch([core, scout, builder]) {
    return [
        {
            text: "Can we open the waitlist on Friday?"
        },
        {
            agent: core,
            text: "@Scout check the launch plan. @Builder test the signup form."
        },
        {
            agent: scout,
            status: "Researching",
            text: "Email beta users first so we can catch issues before the public demo."
        },
        {
            agent: builder,
            status: "Testing",
            text: "Fixed a blank email bug. All 12 signup tests now pass."
        },
        {
            agent: core,
            status: "Reviewing",
            text: "Ready for Friday. Beta invites at 9 AM, public demo at noon."
        }
    ];
}
function replies(text, recipients, skills) {
    const greeting = /^(hi|hello|hey|help|what can you do)\b/i.test(text);
    const launchTask = /launch|signup|waitlist|release|beta|friday|channel|campaign|demo|market/i.test(text);
    const writing = /draft|write|post|copy|email|announce/i.test(text);
    const coding = /code|bug|build|test|fix|form/i.test(text);
    const topic = text.length > 58 ? text.slice(0, 55) + "…" : text;
    return recipients.map((agent)=>{
        let result;
        if (greeting) {
            result = [
                "Hi! I coordinate the team. Try asking us to plan a launch.",
                "Hey! I compare sources. Ask me which launch channel to use.",
                "Hi! I test the signup flow. Ask me to check the form."
            ][agent.slot] || agent.instructions || "Hi! Give me a skill to try.";
        } else if (agent.slot === 0) {
            result = writing ? "Lead with the benefit, show one example, then link to the waitlist." : coding ? "Let’s reproduce the issue, add a failing test, then verify the fix." : launchTask ? "We can launch Friday. I’d start with beta users, check signups, then open the public waitlist." : "I’ll start with “" + topic + "”. What would a successful result look like?";
        } else if (agent.slot === 1) {
            result = coding ? "The last two bug reports both mention pasting spaces into the email field." : writing || launchTask ? "In our sample campaign, email brought 42 signups and social brought 18. I’d start with email." : "I can research “" + topic + "”. Which two options should I compare?";
        } else if (agent.slot === 2) {
            result = writing ? "I checked the invite link on mobile and desktop. Both open the signup form." : coding || launchTask ? "I checked the signup flow. Empty emails are blocked and valid addresses reach the confirmation page." : "For “" + topic + "”, I’d build a small prototype first. What should the first test cover?";
        } else {
            result = skills[agent.skills[0]]?.result || "I’m ready. Add a skill from my agent panel to try a sample task.";
        }
        return {
            agent,
            text: result,
            status: "Typing"
        };
    });
}
function toolTrace(agent, text) {
    const coding = /code|bug|build|test|fix|form/i.test(text);
    const scout = agent.slot === 1;
    const tool = scout ? "Web research" : coding ? "Workspace tests" : "Task planner";
    const call = scout ? "Comparing launch notes and recent sources…" : coding ? "Running the signup checks locally…" : "Breaking the request into next steps…";
    const output = scout ? "3 useful references found · 2 launch channels compared" : coding ? "12 checks passed · 0 blocking issues" : "Plan ready · 3 steps · 1 handoff";
    return [
        {
            kind: "tool",
            tool,
            status: "Calling",
            text: call
        },
        {
            kind: "tool-result",
            tool,
            status: "Done",
            text: output
        }
    ];
}
function useChat(agents, skills, active, direct) {
    const panelRef = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useRef"])(null);
    const input = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useRef"])(null);
    const [draft, setDraft] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])("");
    const [visible, setVisible] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])(false);
    const [thread, setThread] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])(()=>direct ? {
            messages: [
                {
                    agent: direct,
                    text: [
                        "I can turn a goal into a plan. What are we working on?",
                        "I can compare launch channels and research what works. What should I look into?",
                        "I can test the signup flow and track down bugs. What should I check?"
                    ][direct.slot] || "What would you like me to work on?"
                }
            ],
            count: 1
        } : {
            messages: launch(agents),
            count: 2
        });
    const { messages, count } = thread;
    const next = messages[count];
    (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useEffect"])(()=>{
        const observer = new IntersectionObserver(([entry])=>setVisible(entry.intersectionRatio >= 0.35), {
            threshold: 0.35
        });
        observer.observe(panelRef.current);
        return ()=>observer.disconnect();
    }, []);
    (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useEffect"])(()=>{
        if (!visible || !active || !next) return;
        const instant = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
        const timer = setTimeout(()=>{
            setThread({
                messages,
                count: instant ? messages.length : count + 1
            });
        }, instant ? 0 : next.status === "Typing" ? 950 : 2300);
        return ()=>clearTimeout(timer);
    }, [
        active,
        visible,
        messages,
        count,
        next
    ]);
    function mention(name, complete = false) {
        setDraft((value)=>((complete ? value.slice(0, value.lastIndexOf("@")) : value).trimEnd() + " @" + name + " ").trimStart());
        requestAnimationFrame(()=>input.current?.focus());
    }
    function send(message = draft) {
        const value = message.trim();
        if (!value) return;
        const targets = [];
        const question = direct ? value : value.replace(mentionPattern(agents), (match, name)=>{
            const agent = agents.find((item)=>item.name.toLowerCase() === name.toLowerCase());
            if (!targets.includes(agent)) targets.push(agent);
            return "";
        }).trim();
        const history = [
            ...messages.slice(0, count),
            {
                text: value
            }
        ];
        const sample = direct?.skills.map((id)=>skills[id]).find((skill)=>skill.task === value);
        const responses = sample ? [
            {
                agent: direct,
                text: sample.result,
                status: "Typing"
            }
        ] : replies(question || "the launch", direct ? [
            direct
        ] : targets.length ? targets : agents, skills);
        const trace = direct && !sample ? [
            ...toolTrace(direct, question || value),
            ...responses
        ] : responses;
        setThread({
            messages: [
                ...history,
                ...trace
            ],
            count: history.length
        });
        setDraft("");
        input.current?.focus();
    }
    function statusFor(agent) {
        if (!active || !next) return null;
        if (next.status === "Researching" && agent.slot === 2) return "Testing";
        return next.agent.name === agent.name ? next.status : null;
    }
    return {
        statusFor,
        panelRef,
        input,
        draft,
        setDraft,
        mention,
        send,
        next,
        count,
        messages,
        replay: ()=>setThread({
                messages: launch(agents),
                count: 2
            })
    };
}
function mentionPattern(agents) {
    const names = agents.map(({ name })=>name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
    return new RegExp("@(" + names.sort((a, b)=>b.length - a.length).join("|") + ")(?![\\p{L}\\p{N}_])", "giu");
}
function DirectChat({ agent, active, navigate, skills, teamAgents = [
    agent
] }) {
    const chat = useChat([
        agent
    ], skills, active, agent);
    return /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
        ref: chat.panelRef,
        className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].panel + " " + __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].chat + " " + __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].direct,
        hidden: !active,
        children: active && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(TeamChat, {
            chat: chat,
            agents: teamAgents,
            direct: agent,
            navigate: navigate,
            skills: skills
        }, void 0, false, {
            fileName: "[project]/components/TeamChat.jsx",
            lineNumber: 131,
            columnNumber: 18
        }, this)
    }, void 0, false, {
        fileName: "[project]/components/TeamChat.jsx",
        lineNumber: 130,
        columnNumber: 5
    }, this);
}
function TeamChat({ chat, agents, navigate, direct, skills }) {
    const { draft, setDraft, input, count, messages, next, mention } = chat;
    const log = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useRef"])(null);
    const [cursor, setCursor] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])(0);
    const [dismissed, dismiss] = (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useState"])(false);
    const query = draft.match(/(?:^|\s)@([^@]*)$/)?.[1];
    const options = dismissed || query === undefined ? [] : agents.filter((agent)=>agent.name.toLowerCase().startsWith(query.toLowerCase()) || agent.role?.toLowerCase().includes(query.toLowerCase()));
    const pattern = mentionPattern(agents);
    (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useLayoutEffect"])(()=>{
        if (direct || input.current.value) {
            input.current.focus();
            const end = input.current.value.length;
            input.current.setSelectionRange(end, end);
        }
    }, [
        input
    ]);
    (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["useEffect"])(()=>{
        log.current.scrollTop = log.current.scrollHeight;
    }, [
        messages,
        count
    ]);
    function edit(value) {
        dismiss(false);
        setCursor(0);
        setDraft(value);
    }
    return /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["Fragment"], {
        children: [
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].chatHeader,
                children: direct ? /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["Fragment"], {
                    children: [
                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                            "aria-label": "Back to team chat",
                            title: "Team chat",
                            onClick: ()=>navigate("chat"),
                            children: "←"
                        }, void 0, false, {
                            fileName: "[project]/components/TeamChat.jsx",
                            lineNumber: 167,
                            columnNumber: 9
                        }, this),
                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                            className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].identity,
                            children: [
                                /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$components$2f$GhostAvatars$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["GhostAvatar"], {
                                    name: direct.avatar,
                                    size: 38
                                }, void 0, false, {
                                    fileName: "[project]/components/TeamChat.jsx",
                                    lineNumber: 169,
                                    columnNumber: 11
                                }, this),
                                /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                                    children: [
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("h3", {
                                            children: direct.name
                                        }, void 0, false, {
                                            fileName: "[project]/components/TeamChat.jsx",
                                            lineNumber: 170,
                                            columnNumber: 16
                                        }, this),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("small", {
                                            children: direct.model
                                        }, void 0, false, {
                                            fileName: "[project]/components/TeamChat.jsx",
                                            lineNumber: 170,
                                            columnNumber: 38
                                        }, this)
                                    ]
                                }, void 0, true, {
                                    fileName: "[project]/components/TeamChat.jsx",
                                    lineNumber: 170,
                                    columnNumber: 11
                                }, this)
                            ]
                        }, void 0, true, {
                            fileName: "[project]/components/TeamChat.jsx",
                            lineNumber: 168,
                            columnNumber: 9
                        }, this),
                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                            onClick: ()=>navigate("task"),
                            children: "Tasks ›"
                        }, void 0, false, {
                            fileName: "[project]/components/TeamChat.jsx",
                            lineNumber: 172,
                            columnNumber: 9
                        }, this)
                    ]
                }, void 0, true, {
                    fileName: "[project]/components/TeamChat.jsx",
                    lineNumber: 166,
                    columnNumber: 17
                }, this) : /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["Fragment"], {
                    children: [
                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                            children: [
                                /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("h3", {
                                    children: "Team chat"
                                }, void 0, false, {
                                    fileName: "[project]/components/TeamChat.jsx",
                                    lineNumber: 174,
                                    columnNumber: 12
                                }, this),
                                /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                    onClick: ()=>navigate("agents"),
                                    children: [
                                        agents.length,
                                        " agents ›"
                                    ]
                                }, void 0, true, {
                                    fileName: "[project]/components/TeamChat.jsx",
                                    lineNumber: 174,
                                    columnNumber: 30
                                }, this)
                            ]
                        }, void 0, true, {
                            fileName: "[project]/components/TeamChat.jsx",
                            lineNumber: 174,
                            columnNumber: 7
                        }, this),
                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                            "aria-label": "Replay demo",
                            title: "Replay demo",
                            onClick: chat.replay,
                            children: /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("svg", {
                                width: "17",
                                height: "17",
                                viewBox: "0 0 24 24",
                                fill: "none",
                                stroke: "currentColor",
                                strokeWidth: "2",
                                strokeLinecap: "round",
                                strokeLinejoin: "round",
                                "aria-hidden": "true",
                                children: /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("path", {
                                    d: "M3 4v6h6M4 10a8.5 8.5 0 1 1 1 7"
                                }, void 0, false, {
                                    fileName: "[project]/components/TeamChat.jsx",
                                    lineNumber: 176,
                                    columnNumber: 171
                                }, this)
                            }, void 0, false, {
                                fileName: "[project]/components/TeamChat.jsx",
                                lineNumber: 176,
                                columnNumber: 9
                            }, this)
                        }, void 0, false, {
                            fileName: "[project]/components/TeamChat.jsx",
                            lineNumber: 175,
                            columnNumber: 7
                        }, this)
                    ]
                }, void 0, true, {
                    fileName: "[project]/components/TeamChat.jsx",
                    lineNumber: 173,
                    columnNumber: 13
                }, this)
            }, void 0, false, {
                fileName: "[project]/components/TeamChat.jsx",
                lineNumber: 165,
                columnNumber: 5
            }, this),
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                ref: log,
                className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].log,
                role: "log",
                "aria-label": "Simulated conversation",
                children: [
                    messages.slice(0, count).map(({ agent, text, kind, tool, status }, i)=>/*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                            className: kind ? __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].toolEvent : agent ? __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].reply : __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].sent,
                            "data-kind": kind,
                            children: [
                                kind && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["Fragment"], {
                                    children: [
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                            className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].toolIcon,
                                            "aria-hidden": "true",
                                            children: kind === "tool" ? "↗" : "✓"
                                        }, void 0, false, {
                                            fileName: "[project]/components/TeamChat.jsx",
                                            lineNumber: 184,
                                            columnNumber: 13
                                        }, this),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                                            children: [
                                                /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("strong", {
                                                    children: [
                                                        tool,
                                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("small", {
                                                            children: status
                                                        }, void 0, false, {
                                                            fileName: "[project]/components/TeamChat.jsx",
                                                            lineNumber: 185,
                                                            columnNumber: 32
                                                        }, this)
                                                    ]
                                                }, void 0, true, {
                                                    fileName: "[project]/components/TeamChat.jsx",
                                                    lineNumber: 185,
                                                    columnNumber: 18
                                                }, this),
                                                /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                                    children: text
                                                }, void 0, false, {
                                                    fileName: "[project]/components/TeamChat.jsx",
                                                    lineNumber: 185,
                                                    columnNumber: 64
                                                }, this)
                                            ]
                                        }, void 0, true, {
                                            fileName: "[project]/components/TeamChat.jsx",
                                            lineNumber: 185,
                                            columnNumber: 13
                                        }, this)
                                    ]
                                }, void 0, true, {
                                    fileName: "[project]/components/TeamChat.jsx",
                                    lineNumber: 183,
                                    columnNumber: 20
                                }, this),
                                !kind && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["Fragment"], {
                                    children: [
                                        agent && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$components$2f$GhostAvatars$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["GhostAvatar"], {
                                            name: agent.avatar,
                                            size: 36
                                        }, agent.avatar, false, {
                                            fileName: "[project]/components/TeamChat.jsx",
                                            lineNumber: 188,
                                            columnNumber: 21
                                        }, this),
                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                                            children: [
                                                agent && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("strong", {
                                                    children: [
                                                        agent.name,
                                                        /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("small", {
                                                            children: agent.role
                                                        }, void 0, false, {
                                                            fileName: "[project]/components/TeamChat.jsx",
                                                            lineNumber: 190,
                                                            columnNumber: 43
                                                        }, this)
                                                    ]
                                                }, void 0, true, {
                                                    fileName: "[project]/components/TeamChat.jsx",
                                                    lineNumber: 190,
                                                    columnNumber: 23
                                                }, this),
                                                direct ? text : text.split(pattern).map((part, index)=>index % 2 ? /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                                        type: "button",
                                                        onClick: ()=>mention(part),
                                                        children: [
                                                            "@",
                                                            part
                                                        ]
                                                    }, index, true, {
                                                        fileName: "[project]/components/TeamChat.jsx",
                                                        lineNumber: 192,
                                                        columnNumber: 15
                                                    }, this) : part)
                                            ]
                                        }, void 0, true, {
                                            fileName: "[project]/components/TeamChat.jsx",
                                            lineNumber: 189,
                                            columnNumber: 11
                                        }, this)
                                    ]
                                }, void 0, true, {
                                    fileName: "[project]/components/TeamChat.jsx",
                                    lineNumber: 187,
                                    columnNumber: 21
                                }, this)
                            ]
                        }, i, true, {
                            fileName: "[project]/components/TeamChat.jsx",
                            lineNumber: 182,
                            columnNumber: 9
                        }, this)),
                    next && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                        className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].typing,
                        children: [
                            next.agent?.name || next.tool,
                            " is ",
                            next.status.toLowerCase(),
                            "…"
                        ]
                    }, void 0, true, {
                        fileName: "[project]/components/TeamChat.jsx",
                        lineNumber: 197,
                        columnNumber: 16
                    }, this)
                ]
            }, void 0, true, {
                fileName: "[project]/components/TeamChat.jsx",
                lineNumber: 180,
                columnNumber: 5
            }, this),
            direct && count === 1 && !draft && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].suggestions,
                children: [
                    direct.skills.slice(0, 2).map((id)=>/*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                            onClick: ()=>chat.send(skills[id].task),
                            children: [
                                skills[id].task,
                                " ↗"
                            ]
                        }, id, true, {
                            fileName: "[project]/components/TeamChat.jsx",
                            lineNumber: 200,
                            columnNumber: 46
                        }, this)),
                    !direct.skills.length && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                        onClick: ()=>navigate("skills"),
                        children: "+ Add a skill"
                    }, void 0, false, {
                        fileName: "[project]/components/TeamChat.jsx",
                        lineNumber: 201,
                        columnNumber: 33
                    }, this)
                ]
            }, void 0, true, {
                fileName: "[project]/components/TeamChat.jsx",
                lineNumber: 199,
                columnNumber: 41
            }, this),
            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("form", {
                className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].composer,
                onSubmit: (event)=>{
                    event.preventDefault();
                    chat.send();
                },
                onBlur: (event)=>{
                    if (!event.currentTarget.contains(event.relatedTarget)) dismiss(true);
                },
                onKeyDown: (event)=>{
                    if (!options.length) return;
                    if (event.key === "Escape") {
                        event.stopPropagation();
                        dismiss(true);
                    }
                    if (event.target !== input.current || event.nativeEvent.isComposing) return;
                    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
                        event.preventDefault();
                        setCursor((cursor + (event.key === "ArrowDown" ? 1 : -1) + options.length) % options.length);
                    }
                    if (event.key === "Enter") {
                        event.preventDefault();
                        mention(options[cursor]?.name || options[0].name, true);
                    }
                },
                children: [
                    !!options.length && /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("div", {
                        className: __TURBOPACK__imported__module__$5b$project$5d2f$components$2f$desktop$2e$module$2e$css__$5b$app$2d$ssr$5d$__$28$css__module$29$__["default"].picker,
                        children: options.map((agent, i)=>/*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                                type: "button",
                                "data-current": cursor === i,
                                onClick: ()=>mention(agent.name, true),
                                children: [
                                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])(__TURBOPACK__imported__module__$5b$project$5d2f$components$2f$GhostAvatars$2e$jsx__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["GhostAvatar"], {
                                        name: agent.avatar,
                                        size: 30
                                    }, void 0, false, {
                                        fileName: "[project]/components/TeamChat.jsx",
                                        lineNumber: 221,
                                        columnNumber: 11
                                    }, this),
                                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("span", {
                                        children: [
                                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("strong", {
                                                children: [
                                                    "@",
                                                    agent.name
                                                ]
                                            }, void 0, true, {
                                                fileName: "[project]/components/TeamChat.jsx",
                                                lineNumber: 222,
                                                columnNumber: 17
                                            }, this),
                                            /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("small", {
                                                children: agent.role
                                            }, void 0, false, {
                                                fileName: "[project]/components/TeamChat.jsx",
                                                lineNumber: 222,
                                                columnNumber: 47
                                            }, this)
                                        ]
                                    }, void 0, true, {
                                        fileName: "[project]/components/TeamChat.jsx",
                                        lineNumber: 222,
                                        columnNumber: 11
                                    }, this)
                                ]
                            }, agent.name, true, {
                                fileName: "[project]/components/TeamChat.jsx",
                                lineNumber: 219,
                                columnNumber: 36
                            }, this))
                    }, void 0, false, {
                        fileName: "[project]/components/TeamChat.jsx",
                        lineNumber: 218,
                        columnNumber: 28
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                        type: "button",
                        "aria-label": "Mention an agent",
                        "aria-expanded": !!options.length,
                        onClick: ()=>{
                            if (options.length) dismiss(true);
                            else if (query !== undefined && agents.some((a)=>a.name.toLowerCase().startsWith(query.toLowerCase()))) edit(draft);
                            else edit(draft.trimEnd() + (draft.trim() ? " @" : "@"));
                            input.current.focus();
                        },
                        children: "@"
                    }, void 0, false, {
                        fileName: "[project]/components/TeamChat.jsx",
                        lineNumber: 225,
                        columnNumber: 7
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("input", {
                        ref: input,
                        value: draft,
                        onChange: (event)=>edit(event.target.value),
                        maxLength: 300,
                        "aria-label": direct ? "Message " + direct.name : "Message the team",
                        placeholder: direct ? "Message " + direct.name + "…" : "Ask the team…",
                        autoComplete: "off"
                    }, void 0, false, {
                        fileName: "[project]/components/TeamChat.jsx",
                        lineNumber: 231,
                        columnNumber: 7
                    }, this),
                    /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("button", {
                        "aria-label": "Send message",
                        disabled: !draft.trim(),
                        children: /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("svg", {
                            width: "18",
                            height: "18",
                            viewBox: "0 0 24 24",
                            fill: "none",
                            stroke: "currentColor",
                            strokeWidth: "2.3",
                            strokeLinecap: "round",
                            strokeLinejoin: "round",
                            "aria-hidden": "true",
                            children: /*#__PURE__*/ (0, __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$next$2f$dist$2f$server$2f$route$2d$modules$2f$app$2d$page$2f$vendored$2f$ssr$2f$react$2d$jsx$2d$dev$2d$runtime$2e$js__$5b$app$2d$ssr$5d$__$28$ecmascript$29$__["jsxDEV"])("path", {
                                d: "M12 20V4m-7 7 7-7 7 7"
                            }, void 0, false, {
                                fileName: "[project]/components/TeamChat.jsx",
                                lineNumber: 234,
                                columnNumber: 173
                            }, this)
                        }, void 0, false, {
                            fileName: "[project]/components/TeamChat.jsx",
                            lineNumber: 234,
                            columnNumber: 9
                        }, this)
                    }, void 0, false, {
                        fileName: "[project]/components/TeamChat.jsx",
                        lineNumber: 233,
                        columnNumber: 7
                    }, this)
                ]
            }, void 0, true, {
                fileName: "[project]/components/TeamChat.jsx",
                lineNumber: 203,
                columnNumber: 5
            }, this)
        ]
    }, void 0, true, {
        fileName: "[project]/components/TeamChat.jsx",
        lineNumber: 164,
        columnNumber: 10
    }, this);
}
})]})(),"[project]/components/desktop.module.css [app-ssr] (css module)",((__turbopack_context__) => {

__turbopack_context__.v({
  "actions": "desktop-module__AfBkoW__actions",
  "back": "desktop-module__AfBkoW__back",
  "bar": "desktop-module__AfBkoW__bar",
  "bounds": "desktop-module__AfBkoW__bounds",
  "chat": "desktop-module__AfBkoW__chat",
  "chatHeader": "desktop-module__AfBkoW__chatHeader",
  "choices": "desktop-module__AfBkoW__choices",
  "composer": "desktop-module__AfBkoW__composer",
  "content": "desktop-module__AfBkoW__content",
  "desktop": "desktop-module__AfBkoW__desktop",
  "detail": "desktop-module__AfBkoW__detail",
  "direct": "desktop-module__AfBkoW__direct",
  "field": "desktop-module__AfBkoW__field",
  "float": "desktop-module__AfBkoW__float",
  "form": "desktop-module__AfBkoW__form",
  "ghost-avatar": "desktop-module__AfBkoW__ghost-avatar",
  "hint": "desktop-module__AfBkoW__hint",
  "identity": "desktop-module__AfBkoW__identity",
  "log": "desktop-module__AfBkoW__log",
  "member": "desktop-module__AfBkoW__member",
  "output": "desktop-module__AfBkoW__output",
  "panel": "desktop-module__AfBkoW__panel",
  "picker": "desktop-module__AfBkoW__picker",
  "primary": "desktop-module__AfBkoW__primary",
  "rail": "desktop-module__AfBkoW__rail",
  "reply": "desktop-module__AfBkoW__reply",
  "row": "desktop-module__AfBkoW__row",
  "sent": "desktop-module__AfBkoW__sent",
  "suggestions": "desktop-module__AfBkoW__suggestions",
  "target": "desktop-module__AfBkoW__target",
  "toolEvent": "desktop-module__AfBkoW__toolEvent",
  "toolIcon": "desktop-module__AfBkoW__toolIcon",
  "typing": "desktop-module__AfBkoW__typing",
  "workspace": "desktop-module__AfBkoW__workspace",
});
})];

//# sourceMappingURL=components_1g9tuk5c8y7i9._.js.map