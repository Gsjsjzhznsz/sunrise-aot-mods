//! 静态链接进 wasm32 客户端的内置模组表 —— 由 sunrise-aot-mods CI 生成。
//! 来源与版本：bundle/mods-manifest.json；抓取/构建状态：status.json。
//! 浏览器无动态加载器，"AOT = 模组源码预编译进 wasm 本体"。
use sunrise_mod_host::BuiltInMod;

pub static BUILTINS: &[BuiltInMod] = &[
    BuiltInMod { manifest_toml: ::sunrise_inventory::MANIFEST_TOML, hooks: ::sunrise_inventory::mod_hooks },
    BuiltInMod { manifest_toml: ::jei::MANIFEST_TOML, hooks: ::jei::mod_hooks },
    BuiltInMod { manifest_toml: ::sunrise_video_plus::MANIFEST_TOML, hooks: ::sunrise_video_plus::mod_hooks },
    // AOT：advplus 1.0.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/advplus/sunrise-mod.toml"), hooks: ::mod_advplus::hooks },
    // AOT：appleskin 0.3.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/appleskin/sunrise-mod.toml"), hooks: ::mod_appleskin::hooks },
    // AOT：armorhud 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/armor-hud/sunrise-mod.toml"), hooks: ::mod_armorhud::hooks },
    // AOT：auto_fishing 1.1.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/auto_fishing/sunrise-mod.toml"), hooks: ::mod_auto_fishing::hooks },
    // AOT：autologin 1.2.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/autologin/sunrise-mod.toml"), hooks: ::mod_autologin::hooks },
    // AOT：badwithernocookie 0.5.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/badwithernocookie/sunrise-mod.toml"), hooks: ::mod_badwithernocookie::hooks },
    // AOT：bebpm 1.0.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/bebpm/sunrise-mod.toml"), hooks: ::mod_bebpm::hooks },
    // AOT：betterdays 0.5.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/better-days/sunrise-mod.toml"), hooks: ::mod_betterdays::hooks },
    // AOT：betterpingdisplay 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/better-ping-display/sunrise-mod.toml"), hooks: ::mod_betterpingdisplay::hooks },
    // AOT：betterthanmending 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/better-than-mending/sunrise-mod.toml"), hooks: ::mod_betterthanmending::hooks },
    // AOT：better_inventory 1.0.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/better_inventory/sunrise-mod.toml"), hooks: ::mod_better_inventory::hooks },
    // AOT：botania 0.7.0-alpha.1（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/botania/sunrise-mod.toml"), hooks: ::mod_botania::hooks },
    // AOT：bridgingmod 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/bridging-mod/sunrise-mod.toml"), hooks: ::mod_bridgingmod::hooks },
    // AOT：chatty 1.0.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/chatty/sunrise-mod.toml"), hooks: ::mod_chatty::hooks },
    // AOT：chunksmith_bridge 0.1.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/chunksmith_bridge/sunrise-mod.toml"), hooks: ::mod_chunksmith_bridge::hooks },
    // AOT：cloudglass 1.1.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/cloudglass/sunrise-mod.toml"), hooks: ::mod_cloudglass::hooks },
    // AOT：clumps 0.6.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/clumps/sunrise-mod.toml"), hooks: ::mod_clumps::hooks },
    // AOT：clutter 0.3.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/clutter/sunrise-mod.toml"), hooks: ::mod_clutter::hooks },
    // AOT：convenientnametags 1.1.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/convenient-name-tags/sunrise-mod.toml"), hooks: ::mod_convenientnametags::hooks },
    // AOT：cropsloverain 0.5.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/crops-love-rain/sunrise-mod.toml"), hooks: ::mod_cropsloverain::hooks },
    // AOT：cutthrough 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/cut-through/sunrise-mod.toml"), hooks: ::mod_cutthrough::hooks },
    // AOT：deepbore_quarry 0.4.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/deepbore-quarry/sunrise-mod.toml"), hooks: ::mod_deepbore_quarry::hooks },
    // AOT：disenchanting_table 5.1.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/dis-enchanting-table/sunrise-mod.toml"), hooks: ::mod_disenchanting_table::hooks },
    // AOT：enchantmentdescriptions 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/enchantment-descriptions/sunrise-mod.toml"), hooks: ::mod_enchantmentdescriptions::hooks },
    // AOT：factory_blocks 1.4.9（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/factory-blocks/sunrise-mod.toml"), hooks: ::factory_blocks::hooks },
    // AOT：fallingleaves 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/falling-leaves/sunrise-mod.toml"), hooks: ::mod_fallingleaves::hooks },
    // AOT：invisibleframes 0.5.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/invisible-frames/sunrise-mod.toml"), hooks: ::mod_invisibleframes::hooks },
    // AOT：ironchest 0.1.1（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/ironchest/sunrise-mod.toml"), hooks: ::mod_ironchest::hooks },
    // AOT：letmeafk 1.1.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/letmeafk/sunrise-mod.toml"), hooks: ::mod_letmeafk::hooks },
    // AOT：locator_heads 1.1.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/locator_heads/sunrise-mod.toml"), hooks: ::mod_locator_heads::hooks },
    // AOT：mcwdoors 0.3.7（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/macaws-doors/sunrise-mod.toml"), hooks: ::mcwdoors::hooks },
    // AOT：mcwfences 1.2.7（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/macaws-fences-and-walls/sunrise-mod.toml"), hooks: ::mcwfences::hooks },
    // AOT：mcwpaths 0.2.10（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/macaws-paths-and-pavings/sunrise-mod.toml"), hooks: ::mcwpaths::hooks },
    // AOT：mcaccel 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/minecraft-accelerated/sunrise-mod.toml"), hooks: ::mod_mcaccel::hooks },
    // AOT：morechathistory 0.5.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/morechathistory/sunrise-mod.toml"), hooks: ::mod_morechathistory::hooks },
    // AOT：motion_blur 0.1.9（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/motion_blur/sunrise-mod.toml"), hooks: ::mod_motion_blur::hooks },
    // AOT：overflowingbars 0.5.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/overflowing-bars/sunrise-mod.toml"), hooks: ::mod_overflowingbars::hooks },
    // AOT：owo 0.13.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/owo/sunrise-mod.toml"), hooks: ::mod_owo::hooks },
    // AOT：pickupnotifier 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/pick-up-notifier/sunrise-mod.toml"), hooks: ::mod_pickupnotifier::hooks },
    // AOT：playeranimator 0.1.1（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/playeranimator/sunrise-mod.toml"), hooks: ::mod_playeranimator::hooks },
    // AOT：preferredgamerules 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/preferred-gamerules/sunrise-mod.toml"), hooks: ::mod_preferredgamerules::hooks },
    // AOT：respectmytrims 0.5.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/respect-my-trims/sunrise-mod.toml"), hooks: ::mod_respectmytrims::hooks },
    // AOT：rightclickharvest 0.5.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/right-click-harvest/sunrise-mod.toml"), hooks: ::mod_rightclickharvest::hooks },
    // AOT：safespawn 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/safe-spawn/sunrise-mod.toml"), hooks: ::mod_safespawn::hooks },
    // AOT：securecrops 0.5.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/secure-crops/sunrise-mod.toml"), hooks: ::mod_securecrops::hooks },
    // AOT：smwyg 0.5.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/show-me-what-you-got/sunrise-mod.toml"), hooks: ::mod_smwyg::hooks },
    // AOT：shulker_tooltip 0.1.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/shulker_tooltip/sunrise-mod.toml"), hooks: ::mod_shulker_tooltip::hooks },
    // AOT：sootychimneys 0.6.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sooty-chimneys/sunrise-mod.toml"), hooks: ::mod_sootychimneys::hooks },
    // AOT：statsplus 1.0.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/statsplus/sunrise-mod.toml"), hooks: ::mod_statsplus::hooks },
    // AOT：sunny_ultimine 0.1.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sunny_ultimine/sunrise-mod.toml"), hooks: ::mod_sunny_ultimine::hooks },
    // AOT：sunnyf3 1.0.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sunnyf3/sunrise-mod.toml"), hooks: ::mod_sunnyf3::hooks },
    // AOT：sunnymods 1.0.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sunnymods/sunrise-mod.toml"), hooks: ::mod_sunnymods::hooks },
    // AOT：sunrise_tweaks 0.1.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sunrise_tweaks/sunrise-mod.toml"), hooks: ::mod_sunrise_tweaks::hooks },
    // AOT：supercam 1.0.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/supercam/sunrise-mod.toml"), hooks: ::mod_supercam::hooks },
];
