//! 静态链接进 wasm32 客户端的内置模组表 —— 由 sunrise-aot-mods CI 生成。
//! 来源与版本：bundle/mods-manifest.json；抓取/构建状态：status.json。
//! 浏览器无动态加载器，"AOT = 模组源码预编译进 wasm 本体"。
use sunrise_mod_host::BuiltInMod;

pub static BUILTINS: &[BuiltInMod] = &[
    BuiltInMod { manifest_toml: ::sunrise_inventory::MANIFEST_TOML, hooks: ::sunrise_inventory::mod_hooks },
    BuiltInMod { manifest_toml: ::jei::MANIFEST_TOML, hooks: ::jei::mod_hooks },
    BuiltInMod { manifest_toml: ::sunrise_video_plus::MANIFEST_TOML, hooks: ::sunrise_video_plus::mod_hooks },
    // AOT：appleskin 0.3.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/appleskin/sunrise-mod.toml"), hooks: ::mod_appleskin::hooks },
    // AOT：armorhud 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/armor-hud/sunrise-mod.toml"), hooks: ::mod_armorhud::hooks },
    // AOT：villagefolk 1.0.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/villagefolk/sunrise-mod.toml"), hooks: ::mod_villagefolk::hooks },
    // AOT：zoom 3.0.3（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/zoom/sunrise-mod.toml"), hooks: ::mod_zoom::hooks },
];
