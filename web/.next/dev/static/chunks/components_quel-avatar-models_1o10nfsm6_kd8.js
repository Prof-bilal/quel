(globalThis.TURBOPACK||(globalThis.TURBOPACK=[])).push(["object"==typeof document?document.currentScript:void 0,"[project]/components/quel-avatar-models.js [app-client] (ecmascript)",((__turbopack_context__) => {
"use strict";

__turbopack_context__.s([
    "createQuelAvatarModels",
    ()=>createQuelAvatarModels
]);
var __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$three$2f$build$2f$three$2e$core$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__ = __turbopack_context__.i("[project]/node_modules/three/build/three.core.js [app-client] (ecmascript)");
;
function createQuelAvatarModels() {
    const assets = [];
    const track = (asset)=>{
        assets.push(asset);
        return asset;
    };
    const finish = (color, roughness = 0.62)=>track(new __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$three$2f$build$2f$three$2e$core$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["MeshStandardMaterial"]({
            color,
            roughness
        }));
    const ceramic = finish("#e9dfc9");
    const graphite = finish("#222827", 0.35);
    const trim = finish("#485451", 0.43);
    const amber = finish("#f8a250", 0.38);
    const lamp = track(new __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$three$2f$build$2f$three$2e$core$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["MeshStandardMaterial"]({
        color: "#ffb870",
        emissive: "#ff7f28",
        emissiveIntensity: 0.28
    }));
    const eye = track(new __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$three$2f$build$2f$three$2e$core$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["MeshStandardMaterial"]({
        color: "#e9fbeb",
        emissive: "#c1edce",
        emissiveIntensity: 0.2
    }));
    const sphere = track(new __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$three$2f$build$2f$three$2e$core$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["SphereGeometry"](1, 20, 14));
    const cube = track(new __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$three$2f$build$2f$three$2e$core$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["BoxGeometry"](1, 1, 1));
    const disc = track(new __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$three$2f$build$2f$three$2e$core$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["CylinderGeometry"](1, 1, 1, 28));
    const arc = track(new __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$three$2f$build$2f$three$2e$core$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["TorusGeometry"](0.28, 0.055, 10, 24, Math.PI * 1.65));
    // The squarish crown and two feet echo a compact piece of desktop hardware.
    const profile = new __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$three$2f$build$2f$three$2e$core$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["Shape"]();
    profile.moveTo(-0.54, -0.4);
    profile.bezierCurveTo(-0.58, -0.18, -0.52, 0.24, -0.43, 0.48);
    profile.quadraticCurveTo(-0.37, 0.65, -0.14, 0.66);
    profile.quadraticCurveTo(0.3, 0.69, 0.43, 0.51);
    profile.bezierCurveTo(0.53, 0.37, 0.57, -0.2, 0.5, -0.41);
    profile.quadraticCurveTo(0.47, -0.55, 0.29, -0.58);
    profile.quadraticCurveTo(0.18, -0.59, 0.12, -0.48);
    profile.quadraticCurveTo(0.02, -0.39, -0.09, -0.48);
    profile.quadraticCurveTo(-0.18, -0.58, -0.32, -0.56);
    profile.quadraticCurveTo(-0.49, -0.55, -0.54, -0.4);
    const shell = track(new __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$three$2f$build$2f$three$2e$core$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["ExtrudeGeometry"](profile, {
        depth: 0.48,
        bevelEnabled: true,
        bevelSize: 0.08,
        bevelThickness: 0.105,
        bevelSegments: 5,
        curveSegments: 12
    }));
    shell.translate(0, 0, -0.24);
    function part(group, geometry, material, position, scale) {
        const mesh = new __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$three$2f$build$2f$three$2e$core$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["Mesh"](geometry, material);
        mesh.position.set(...position);
        if (scale) mesh.scale.set(...scale);
        group.add(mesh);
        return mesh;
    }
    function ghost(role) {
        const group = new __TURBOPACK__imported__module__$5b$project$5d2f$node_modules$2f$three$2f$build$2f$three$2e$core$2e$js__$5b$app$2d$client$5d$__$28$ecmascript$29$__["Group"]();
        const eyes = [];
        const wide = role === "builder";
        const tall = role === "scout";
        part(group, shell, ceramic, [
            0,
            0,
            0
        ], [
            wide ? 1.22 : 1,
            tall ? 1.11 : wide ? 0.93 : 1,
            1
        ]);
        part(group, sphere, trim, [
            0,
            0.19,
            0.34
        ], [
            0.46,
            0.275,
            0.09
        ]);
        part(group, sphere, graphite, [
            0,
            0.19,
            0.4
        ], [
            0.43,
            0.235,
            0.066
        ]);
        for (const side of [
            -1,
            1
        ]){
            eyes.push(part(group, sphere, eye, [
                side * 0.13,
                0.205,
                0.464
            ], [
                0.041,
                0.094,
                0.016
            ]));
            const foot = part(group, sphere, ceramic, [
                side * 0.48,
                -0.21,
                0.03
            ], [
                0.21,
                0.115,
                0.19
            ]);
            foot.rotation.z = side * (role === "ghost" ? 0.68 : -0.44);
        }
        part(group, sphere, lamp, [
            0.31,
            -0.29,
            0.351
        ], [
            0.046,
            0.046,
            0.023
        ]);
        for (const x of [
            -0.35,
            -0.27,
            -0.19
        ]){
            part(group, sphere, trim, [
                x,
                -0.3,
                0.347
            ], [
                0.023,
                0.063,
                0.018
            ]).rotation.z = -0.32;
        }
        switch(role){
            case "core":
                part(group, arc, amber, [
                    0.18,
                    0.62,
                    -0.05
                ]).rotation.set(0.38, -0.25, -0.3);
                part(group, sphere, lamp, [
                    0.43,
                    0.82,
                    0.06
                ], [
                    0.085,
                    0.085,
                    0.085
                ]);
                break;
            case "scout":
                {
                    const sensor = part(group, disc, amber, [
                        0.46,
                        0.56,
                        0.26
                    ], [
                        0.19,
                        0.18,
                        0.19
                    ]);
                    sensor.rotation.x = Math.PI / 2;
                    const glass = part(group, disc, graphite, [
                        0.46,
                        0.56,
                        0.365
                    ], [
                        0.137,
                        0.07,
                        0.137
                    ]);
                    glass.rotation.x = Math.PI / 2;
                    part(group, sphere, lamp, [
                        0.41,
                        0.61,
                        0.403
                    ], [
                        0.033,
                        0.033,
                        0.022
                    ]);
                    break;
                }
            case "builder":
                part(group, cube, trim, [
                    0,
                    0.55,
                    -0.065
                ], [
                    1.3,
                    0.17,
                    0.55
                ]);
                for (const x of [
                    -0.39,
                    0,
                    0.39
                ]){
                    part(group, cube, amber, [
                        x,
                        0.67,
                        -0.06
                    ], [
                        0.22,
                        0.13,
                        0.51
                    ]);
                }
                part(group, cube, amber, [
                    0.62,
                    -0.07,
                    0.045
                ], [
                    0.15,
                    0.34,
                    0.24
                ]);
                break;
            case "studio":
                for (const [index, angle] of [
                    -0.37,
                    -0.12,
                    0.15
                ].entries()){
                    const leaf = part(group, cube, index === 1 ? trim : amber, [
                        -0.69 + index * 0.07,
                        0.18 + index * 0.2,
                        -0.025 - index * 0.08
                    ], [
                        0.32,
                        0.48,
                        0.08
                    ]);
                    leaf.rotation.z = angle;
                }
                break;
        }
        return {
            group,
            eyes
        };
    }
    return {
        ghost,
        dispose () {
            assets.forEach((asset)=>asset.dispose());
        }
    };
}
if (typeof globalThis.$RefreshHelpers$ === 'object' && globalThis.$RefreshHelpers !== null) {
    __turbopack_context__.k.registerExports(__turbopack_context__.m, globalThis.$RefreshHelpers$);
}
})]);

//# sourceMappingURL=components_quel-avatar-models_1o10nfsm6_kd8.js.map