//! 静态链接进 wasm32 客户端的内置模组表 —— 由 sunrise-aot-mods CI 生成。
//! 来源与版本：bundle/mods-manifest.json；抓取/构建状态：status.json。
//! 浏览器无动态加载器，"AOT = 模组源码预编译进 wasm 本体"。
use sunrise_mod_host::BuiltInMod;

pub static BUILTINS: &[BuiltInMod] = &[
    BuiltInMod { manifest_toml: ::sunrise_inventory::MANIFEST_TOML, hooks: ::sunrise_inventory::mod_hooks },
    BuiltInMod { manifest_toml: ::jei::MANIFEST_TOML, hooks: ::jei::mod_hooks },
    BuiltInMod { manifest_toml: ::sunrise_video_plus::MANIFEST_TOML, hooks: ::sunrise_video_plus::mod_hooks },
    // AOT：accelerateddecay 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/accelerated-decay/sunrise-mod.toml"), hooks: ::mod_accelerateddecay::hooks },
    // AOT：additional_lights 3.1.11（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/additional-lights/sunrise-mod.toml"), hooks: ::additional_lights::hooks },
    // AOT：advplus 1.0.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/advplus/sunrise-mod.toml"), hooks: ::mod_advplus::hooks },
    // AOT：ae2 15.4.17（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/ae2/sunrise-mod.toml"), hooks: ::mod_ae2::hooks },
    // AOT：apothic_spawners 2.0.1（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/apothic_spawners/sunrise-mod.toml"), hooks: ::mod_apothic_spawners::hooks },
    // AOT：appleskin 0.3.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/appleskin/sunrise-mod.toml"), hooks: ::mod_appleskin::hooks },
    // AOT：armorhud 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/armor-hud/sunrise-mod.toml"), hooks: ::mod_armorhud::hooks },
    // AOT：armorstatues 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/armor-statues/sunrise-mod.toml"), hooks: ::mod_armorstatues::hooks },
    // AOT：auk 0.1.1（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/auk/sunrise-mod.toml"), hooks: ::mod_auk::hooks },
    // AOT：auto_fishing 1.1.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/auto_fishing/sunrise-mod.toml"), hooks: ::mod_auto_fishing::hooks },
    // AOT：autologin 1.2.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/autologin/sunrise-mod.toml"), hooks: ::mod_autologin::hooks },
    // AOT：avaritia 1.100.0-alpha.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/avaritia/sunrise-mod.toml"), hooks: ::mod_avaritia::hooks },
    // AOT：backpack 2.6.18-alpha.1（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/backpack/sunrise-mod.toml"), hooks: ::mod_backpack::hooks },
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
    // AOT：blackbirds 0.1.1（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/blackbirds/sunrise-mod.toml"), hooks: ::mod_blackbirds::hooks },
    // AOT：blockrunner 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/block-runner/sunrise-mod.toml"), hooks: ::mod_blockrunner::hooks },
    // AOT：bloodmagic 3.3.8-alpha.1（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/bloodmagic/sunrise-mod.toml"), hooks: ::mod_bloodmagic::hooks },
    // AOT：botania 0.7.0-alpha.1（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/botania/sunrise-mod.toml"), hooks: ::mod_botania::hooks },
    // AOT：bridgingmod 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/bridging-mod/sunrise-mod.toml"), hooks: ::mod_bridgingmod::hooks },
    // AOT：butterflies 0.1.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/butterflies/sunrise-mod.toml"), hooks: ::mod_butterflies::hooks },
    // AOT：carryon 0.5.7（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/carry-on/sunrise-mod.toml"), hooks: ::mod_carryon::hooks },
    // AOT：chatty 1.0.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/chatty/sunrise-mod.toml"), hooks: ::mod_chatty::hooks },
    // AOT：chunksmith_bridge 0.1.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/chunksmith_bridge/sunrise-mod.toml"), hooks: ::mod_chunksmith_bridge::hooks },
    // AOT：clickthrough 0.1.0（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/clickthrough/sunrise-mod.toml"), hooks: ::mod_clickthrough::hooks },
    // AOT：cloudglass 1.1.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/cloudglass/sunrise-mod.toml"), hooks: ::mod_cloudglass::hooks },
    // AOT：clumps 0.6.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/clumps/sunrise-mod.toml"), hooks: ::mod_clumps::hooks },
    // AOT：clutter 0.3.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/clutter/sunrise-mod.toml"), hooks: ::mod_clutter::hooks },
    // AOT：comforts 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/comforts/sunrise-mod.toml"), hooks: ::mod_comforts::hooks },
    // AOT：convenientnametags 1.1.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/convenient-name-tags/sunrise-mod.toml"), hooks: ::mod_convenientnametags::hooks },
    // AOT：creature 0.4.7（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/creature/sunrise-mod.toml"), hooks: ::mod_creature::hooks },
    // AOT：cropsloverain 0.5.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/crops-love-rain/sunrise-mod.toml"), hooks: ::mod_cropsloverain::hooks },
    // AOT：curios 0.1.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/curios/sunrise-mod.toml"), hooks: ::mod_curios::hooks },
    // AOT：cutthrough 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/cut-through/sunrise-mod.toml"), hooks: ::mod_cutthrough::hooks },
    // AOT：cyclops 0.1.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/cyclops/sunrise-mod.toml"), hooks: ::mod_cyclops::hooks },
    // AOT：deepbore_quarry 0.4.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/deepbore-quarry/sunrise-mod.toml"), hooks: ::mod_deepbore_quarry::hooks },
    // AOT：disenchanting_table 5.1.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/dis-enchanting-table/sunrise-mod.toml"), hooks: ::mod_disenchanting_table::hooks },
    // AOT：dung_beetles 0.1.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/dung_beetles/sunrise-mod.toml"), hooks: ::mod_dung_beetles::hooks },
    // AOT：dynamicfps 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/dynamic-fps/sunrise-mod.toml"), hooks: ::mod_dynamicfps::hooks },
    // AOT：earshot 2.0.13（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/earshot/sunrise-mod.toml"), hooks: ::mod_earshot::hooks },
    // AOT：easyanvils 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/easy-anvils/sunrise-mod.toml"), hooks: ::mod_easyanvils::hooks },
    // AOT：easymagic 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/easy-magic/sunrise-mod.toml"), hooks: ::mod_easymagic::hooks },
    // AOT：elephant 0.1.1（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/elephant/sunrise-mod.toml"), hooks: ::mod_elephant::hooks },
    // AOT：elevatorid 1.16.12（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/elevatorid/sunrise-mod.toml"), hooks: ::mod_elevatorid::hooks },
    // AOT：enchantmentdescriptions 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/enchantment-descriptions/sunrise-mod.toml"), hooks: ::mod_enchantmentdescriptions::hooks },
    // AOT：factory_blocks 1.4.9（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/factory-blocks/sunrise-mod.toml"), hooks: ::factory_blocks::hooks },
    // AOT：fairies 0.1.7（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/fairies/sunrise-mod.toml"), hooks: ::mod_fairies::hooks },
    // AOT：fallingleaves 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/falling-leaves/sunrise-mod.toml"), hooks: ::mod_fallingleaves::hooks },
    // AOT：fallingtrees 0.5.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/falling-trees/sunrise-mod.toml"), hooks: ::mod_fallingtrees::hooks },
    // AOT：fast_totem 1.0.0（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/fast_totem/sunrise-mod.toml"), hooks: ::mod_fast_totem::hooks },
    // AOT：fireflies 0.1.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/fireflies/sunrise-mod.toml"), hooks: ::mod_fireflies::hooks },
    // AOT：flying_fish 0.1.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/flying_fish/sunrise-mod.toml"), hooks: ::mod_flying_fish::hooks },
    // AOT：frontier 1.0.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/frontier/sunrise-mod.toml"), hooks: ::mod_frontier::hooks },
    // AOT：gamma_utils_sunrise 0.1.0（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/gamma_utils_sunrise/sunrise-mod.toml"), hooks: ::mod_gamma_utils_sunrise::hooks },
    // AOT：guideme 0.1.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/guideme/sunrise-mod.toml"), hooks: ::mod_guideme::hooks },
    // AOT：holo_damage_indicator_sunrise 0.1.1（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/holo_damage_indicator_sunrise/sunrise-mod.toml"), hooks: ::mod_holo_damage_indicator_sunrise::hooks },
    // AOT：hookline 1.0.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/hookline/sunrise-mod.toml"), hooks: ::mod_hookline::hooks },
    // AOT：hostilenetworks 7.0.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/hostilenetworks/sunrise-mod.toml"), hooks: ::mod_hostilenetworks::hooks },
    // AOT：invisibleframes 0.5.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/invisible-frames/sunrise-mod.toml"), hooks: ::mod_invisibleframes::hooks },
    // AOT：invmove 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/invmove/sunrise-mod.toml"), hooks: ::mod_invmove::hooks },
    // AOT：ironfurnaces 4.4.17（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/iron-furnaces-arismoko/sunrise-mod.toml"), hooks: ::mod_ironfurnaces::hooks },
    // AOT：ironchest 0.1.1（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/ironchest/sunrise-mod.toml"), hooks: ::mod_ironchest::hooks },
    // AOT：jade 26.3.18（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/jade/sunrise-mod.toml"), hooks: ::mod_jade::hooks },
    // AOT：jei 0.5.8（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/jei/sunrise-mod.toml"), hooks: ::mod_jei::hooks },
    // AOT：jellyfish 0.1.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/jellyfish/sunrise-mod.toml"), hooks: ::mod_jellyfish::hooks },
    // AOT：ladybugs 0.1.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/ladybugs/sunrise-mod.toml"), hooks: ::mod_ladybugs::hooks },
    // AOT：lete114_chop_pop 0.1.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/lete114_chop_pop/sunrise-mod.toml"), hooks: ::chop_pop::hooks },
    // AOT：lete114_leaf_pop 0.1.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/lete114_leaf_pop/sunrise-mod.toml"), hooks: ::leaf_pop::hooks },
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
    // AOT：magma_golem 0.1.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/magma_golem/sunrise-mod.toml"), hooks: ::mod_magma_golem::hooks },
    // AOT：mcaccel 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/minecraft-accelerated/sunrise-mod.toml"), hooks: ::mod_mcaccel::hooks },
    // AOT：modernmarkings 0.4.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/modernmarkings/sunrise-mod.toml"), hooks: ::mod_modernmarkings::hooks },
    // AOT：morechathistory 0.5.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/morechathistory/sunrise-mod.toml"), hooks: ::mod_morechathistory::hooks },
    // AOT：motion_blur 0.1.9（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/motion_blur/sunrise-mod.toml"), hooks: ::mod_motion_blur::hooks },
    // AOT：mousewheelie 0.5.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/mouse-wheelie/sunrise-mod.toml"), hooks: ::mod_mousewheelie::hooks },
    // AOT：mythicupgrades 0.3.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/mythic-upgrades/sunrise-mod.toml"), hooks: ::mod_mythicupgrades::hooks },
    // AOT：overflowingbars 0.5.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/overflowing-bars/sunrise-mod.toml"), hooks: ::mod_overflowingbars::hooks },
    // AOT：owo 0.13.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/owo/sunrise-mod.toml"), hooks: ::mod_owo::hooks },
    // AOT：phasmids 0.1.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/phasmids/sunrise-mod.toml"), hooks: ::mod_phasmids::hooks },
    // AOT：pickupnotifier 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/pick-up-notifier/sunrise-mod.toml"), hooks: ::mod_pickupnotifier::hooks },
    // AOT：pingwheel 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/ping-wheel/sunrise-mod.toml"), hooks: ::mod_pingwheel::hooks },
    // AOT：pipes 1.0.0（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/pipes/sunrise-mod.toml"), hooks: ::mod_pipes::hooks },
    // AOT：playeranimator 0.1.1（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/playeranimator/sunrise-mod.toml"), hooks: ::mod_playeranimator::hooks },
    // AOT：pluto_lib 1.0.0（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/plutolib/sunrise-mod.toml"), hooks: ::mod_pluto_lib::hooks },
    // AOT：preferredgamerules 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/preferred-gamerules/sunrise-mod.toml"), hooks: ::mod_preferredgamerules::hooks },
    // AOT：respectmytrims 0.5.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/respect-my-trims/sunrise-mod.toml"), hooks: ::mod_respectmytrims::hooks },
    // AOT：rightclickharvest 0.5.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/right-click-harvest/sunrise-mod.toml"), hooks: ::mod_rightclickharvest::hooks },
    // AOT：safespawn 0.5.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/safe-spawn/sunrise-mod.toml"), hooks: ::mod_safespawn::hooks },
    // AOT：scorpions 0.1.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/scorpions/sunrise-mod.toml"), hooks: ::mod_scorpions::hooks },
    // AOT：seagulls 0.1.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/seagulls/sunrise-mod.toml"), hooks: ::mod_seagulls::hooks },
    // AOT：securecrops 0.5.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/secure-crops/sunrise-mod.toml"), hooks: ::mod_securecrops::hooks },
    // AOT：shouldersurfing 0.5.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/shoulder-surfing-reloaded/sunrise-mod.toml"), hooks: ::mod_shouldersurfing::hooks },
    // AOT：smwyg 0.5.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/show-me-what-you-got/sunrise-mod.toml"), hooks: ::mod_smwyg::hooks },
    // AOT：shulker_tooltip 0.1.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/shulker_tooltip/sunrise-mod.toml"), hooks: ::mod_shulker_tooltip::hooks },
    // AOT：silentgems 5.3.9（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/silents-gems/sunrise-mod.toml"), hooks: ::silentgems::hooks },
    // AOT：simplylight 0.3.8（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/simply-light/sunrise-mod.toml"), hooks: ::mod_simplylight::hooks },
    // AOT：sootychimneys 0.6.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sooty-chimneys/sunrise-mod.toml"), hooks: ::mod_sootychimneys::hooks },
    // AOT：sophisticatedcore 0.5.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sophisticated-backpacks-and-storage/sunrise-mod.toml"), hooks: ::mod_sophisticatedcore::hooks },
    // AOT：spelunkery 0.1.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/spelunkery/sunrise-mod.toml"), hooks: ::mod_spelunkery::hooks },
    // AOT：sporelins 0.1.6（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sporelins/sunrise-mod.toml"), hooks: ::mod_sporelins::hooks },
    // AOT：statsplus 1.0.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/statsplus/sunrise-mod.toml"), hooks: ::mod_statsplus::hooks },
    // AOT：stellarsky 1.0.0（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/stellarsky/sunrise-mod.toml"), hooks: ::mod_stellarsky::hooks },
    // AOT：storagedrawers 2.3.0-alpha.1（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/storagedrawers/sunrise-mod.toml"), hooks: ::mod_storagedrawers::hooks },
    // AOT：storm_spirits 0.2.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/storm_spirits/sunrise-mod.toml"), hooks: ::mod_storm_spirits::hooks },
    // AOT：strangely_charming 1.0.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/strangely_charming/sunrise-mod.toml"), hooks: ::strangely_charming::hooks },
    // AOT：sunny_ultimine 0.1.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sunny_ultimine/sunrise-mod.toml"), hooks: ::mod_sunny_ultimine::hooks },
    // AOT：sunnyevolution 0.1.0-alpha.2（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sunnyevolution/sunrise-mod.toml"), hooks: ::mod_sunnyevolution::hooks },
    // AOT：sunnyf3 1.0.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sunnyf3/sunrise-mod.toml"), hooks: ::mod_sunnyf3::hooks },
    // AOT：sunnylyrics 0.1.4（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sunnylyrics/sunrise-mod.toml"), hooks: ::mod_sunnylyrics::hooks },
    // AOT：sunnymods 1.0.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sunnymods/sunrise-mod.toml"), hooks: ::mod_sunnymods::hooks },
    // AOT：sunrise_creative_editor 1.1.1（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sunrise_creative_editor/sunrise-mod.toml"), hooks: ::sunrise_creative_editor::hooks },
    // AOT：sunrise_tweaks 0.1.5（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sunrise_tweaks/sunrise-mod.toml"), hooks: ::mod_sunrise_tweaks::hooks },
    // AOT：sunrise_zoom 0.1.1（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sunrise_zoom/sunrise-mod.toml"), hooks: ::mod_sunrise_zoom::hooks },
    // AOT：supercam 1.0.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/supercam/sunrise-mod.toml"), hooks: ::mod_supercam::hooks },
    // AOT：supercapes 1.0.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/supercapes/sunrise-mod.toml"), hooks: ::mod_supercapes::hooks },
    // AOT：tconstruct 3.12.3（sunrise）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/tconstruct/sunrise-mod.toml"), hooks: ::mod_tconstruct::hooks },
    // AOT：accel_torch 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/accel_torch/sunrise-mod.toml"), hooks: ::mod_accel_torch::hooks },
    // AOT：accurate_placement 1.0.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/accurate_placement/sunrise-mod.toml"), hooks: ::mod_accurate_placement::hooks },
    // AOT：actuallyadditions 0.2.8（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/actuallyadditions/sunrise-mod.toml"), hooks: ::actuallyadditions::hooks },
    // AOT：ambientsounds 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/ambientsounds/sunrise-mod.toml"), hooks: ::horizon_ambientsounds::hooks },
    // AOT：artifacts 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/artifacts/sunrise-mod.toml"), hooks: ::artifacts::hooks },
    // AOT：bellsandwhistles 0.3.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/bellsandwhistles/sunrise-mod.toml"), hooks: ::horizon_bellsandwhistles::hooks },
    // AOT：betterdungeons 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/betterdungeons/sunrise-mod.toml"), hooks: ::betterdungeons::hooks },
    // AOT：bettermineshafts 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/bettermineshafts/sunrise-mod.toml"), hooks: ::bettermineshafts::hooks },
    // AOT：bhc 0.2.3（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/bhc/sunrise-mod.toml"), hooks: ::bhc::hooks },
    // AOT：bibliocraft 0.2.3（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/bibliocraft/sunrise-mod.toml"), hooks: ::bibliocraft::hooks },
    // AOT：big_nukes_native 0.4.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/big_nukes_native/sunrise-mod.toml"), hooks: ::mod_big_nukes::hooks },
    // AOT：bigreactors 0.2.5（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/bigreactors/sunrise-mod.toml"), hooks: ::bigreactors::hooks },
    // AOT：blazematica 1.1.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/blazematica/sunrise-mod.toml"), hooks: ::blazematica::hooks },
    // AOT：botanypots 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/botanypots/sunrise-mod.toml"), hooks: ::botanypots::hooks },
    // AOT：buildinggadgets2 0.2.10（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/buildinggadgets2/sunrise-mod.toml"), hooks: ::buildinggadgets2::hooks },
    // AOT：bwncr 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/bwncr/sunrise-mod.toml"), hooks: ::bwncr::hooks },
    // AOT：centered_crosshair 1.0.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/centered_crosshair/sunrise-mod.toml"), hooks: ::mod_centered_crosshair::hooks },
    // AOT：charginggadgets 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/charginggadgets/sunrise-mod.toml"), hooks: ::charginggadgets::hooks },
    // AOT：chathighlight 0.2.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/chathighlight/sunrise-mod.toml"), hooks: ::mod_chathighlight::hooks },
    // AOT：chattimestamps 0.2.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/chattimestamps/sunrise-mod.toml"), hooks: ::mod_chattimestamps::hooks },
    // AOT：chisel 0.2.3（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/chisel/sunrise-mod.toml"), hooks: ::horizon_chisel::hooks },
    // AOT：client_seed_loader 0.1.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/client_seed_loader/sunrise-mod.toml"), hooks: ::client_seed_loader::hooks },
    // AOT：compactmachines 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/compactmachines/sunrise-mod.toml"), hooks: ::compactmachines::hooks },
    // AOT：computercraft 0.2.3（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/computercraft/sunrise-mod.toml"), hooks: ::computercraft::hooks },
    // AOT：constructionstick 0.2.5（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/constructionstick/sunrise-mod.toml"), hooks: ::constructionstick::hooks },
    // AOT：continuity 1.0.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/continuity/sunrise-mod.toml"), hooks: ::mod_continuity::hooks },
    // AOT：coords_hud 3.0.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/coords_hud/sunrise-mod.toml"), hooks: ::mod_coords_hud::hooks },
    // AOT：craftingpad 0.4.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/craftingpad/sunrise-mod.toml"), hooks: ::mod_craftingpad::hooks },
    // AOT：crashutilities 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/crashutilities/sunrise-mod.toml"), hooks: ::crashutilities::hooks },
    // AOT：create_hypertube 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/create_hypertube/sunrise-mod.toml"), hooks: ::create_hypertube::hooks },
    // AOT：createaddition 0.2.16（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/createaddition/sunrise-mod.toml"), hooks: ::createaddition::hooks },
    // AOT：data_exporter 0.2.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/data_exporter/sunrise-mod.toml"), hooks: ::mod_data_exporter::hooks },
    // AOT：dimstorage 0.2.5（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/dimstorage/sunrise-mod.toml"), hooks: ::dimstorage::hooks },
    // AOT：durability 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/durability/sunrise-mod.toml"), hooks: ::mod_durability::hooks },
    // AOT：dynamictrees 0.1.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/dynamictrees/sunrise-mod.toml"), hooks: ::dynamictrees::hooks },
    // AOT：dysoncubeproject 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/dysoncubeproject/sunrise-mod.toml"), hooks: ::horizon_dysoncubeproject::hooks },
    // AOT：elytraslot 0.4.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/elytraslot/sunrise-mod.toml"), hooks: ::mod_elytraslot::hooks },
    // AOT：emojiful 0.4.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/emojiful/sunrise-mod.toml"), hooks: ::mod_emojiful::hooks },
    // AOT：ender_undertow_cinematic 0.1.0-beta.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/ender_undertow_cinematic/sunrise-mod.toml"), hooks: ::ender_undertow::hooks },
    // AOT：enderio 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/enderio/sunrise-mod.toml"), hooks: ::enderio::hooks },
    // AOT：enderstorage 0.2.4（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/enderstorage/sunrise-mod.toml"), hooks: ::enderstorage::hooks },
    // AOT：enhancedvisuals 1.0.4（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/enhancedvisuals/sunrise-mod.toml"), hooks: ::enhancedvisuals::hooks },
    // AOT：eternal_starlight 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/eternal_starlight/sunrise-mod.toml"), hooks: ::eternal_starlight::hooks },
    // AOT：eternity_world_map 0.1.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/eternity_world_map/sunrise-mod.toml"), hooks: ::mod_eternity_world_map::hooks },
    // AOT：evilcraft 0.2.16（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/evilcraft/sunrise-mod.toml"), hooks: ::evilcraft::hooks },
    // AOT：expandeddelight 0.6.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/expandeddelight/sunrise-mod.toml"), hooks: ::mod_expandeddelight::hooks },
    // AOT：extended_industrialization 0.1.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/extended_industrialization/sunrise-mod.toml"), hooks: ::extended_industrialization::hooks },
    // AOT：extradisks 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/extradisks/sunrise-mod.toml"), hooks: ::extradisks::hooks },
    // AOT：farmersdelight 0.5.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/farmersdelight/sunrise-mod.toml"), hooks: ::mod_farmersdelight::hooks },
    // AOT：finteredit 0.1.8（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/finteredit/sunrise-mod.toml"), hooks: ::mod_finteredit::hooks },
    // AOT：first_person_body 2.0.6（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/first_person_body/sunrise-mod.toml"), hooks: ::mod_first_person_body::hooks },
    // AOT：flair 2.0.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/flair/sunrise-mod.toml"), hooks: ::mod_flair::hooks },
    // AOT：fluxnetworks 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/fluxnetworks/sunrise-mod.toml"), hooks: ::fluxnetworks::hooks },
    // AOT：fluxxy_pvp 1.0.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/fluxxy_pvp/sunrise-mod.toml"), hooks: ::mod_fluxxy_pvp::hooks },
    // AOT：fps_overlay 3.0.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/fps_overlay/sunrise-mod.toml"), hooks: ::mod_fps_overlay::hooks },
    // AOT：fpvhorizon 1.2.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/fpvhorizon/sunrise-mod.toml"), hooks: ::mod_fpvhorizon::hooks },
    // AOT：framedblocks 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/framedblocks/sunrise-mod.toml"), hooks: ::horizon_framedblocks::hooks },
    // AOT：freecam_plus 2.0.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/freecam_plus/sunrise-mod.toml"), hooks: ::mod_freecam_plus::hooks },
    // AOT：functionalstorage 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/functionalstorage/sunrise-mod.toml"), hooks: ::functionalstorage::hooks },
    // AOT：gamma 1.0.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/gamma/sunrise-mod.toml"), hooks: ::mod_gamma::hooks },
    // AOT：gateways 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/gateways/sunrise-mod.toml"), hooks: ::gateways::hooks },
    // AOT：glassential 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/glassential/sunrise-mod.toml"), hooks: ::mod_glassential::hooks },
    // AOT：gmut 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/gmut/sunrise-mod.toml"), hooks: ::gmut::hooks },
    // AOT：grindenchantments 0.4.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/grindenchantments/sunrise-mod.toml"), hooks: ::mod_grindenchantments::hooks },
    // AOT：gtceu 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/gtceu/sunrise-mod.toml"), hooks: ::gtceu::hooks },
    // AOT：guard_villagers 0.8.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/guard_villagers/sunrise-mod.toml"), hooks: ::mod_guard_villagers_wasm::hooks },
    // AOT：gyro 1.9.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/gyro/sunrise-mod.toml"), hooks: ::mod_gyro::hooks },
    // AOT：horizonmatica 0.5.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/horizonmatica/sunrise-mod.toml"), hooks: ::horizonmatica::hooks },
    // AOT：iceandfire 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/iceandfire/sunrise-mod.toml"), hooks: ::iceandfire::hooks },
    // AOT：imfast 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/imfast/sunrise-mod.toml"), hooks: ::imfast::hooks },
    // AOT：incontrol 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/incontrol/sunrise-mod.toml"), hooks: ::incontrol::hooks },
    // AOT：industrialforegoing 0.2.5（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/industrialforegoing/sunrise-mod.toml"), hooks: ::industrialforegoing::hooks },
    // AOT：industrialforegoingsouls 0.2.6（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/industrialforegoingsouls/sunrise-mod.toml"), hooks: ::industrialforegoingsouls::hooks },
    // AOT：industrialization_overdrive 0.1.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/industrialization_overdrive/sunrise-mod.toml"), hooks: ::industrialization_overdrive::hooks },
    // AOT：integratedcrafting 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/integratedcrafting/sunrise-mod.toml"), hooks: ::integratedcrafting::hooks },
    // AOT：integrateddynamics 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/integrateddynamics/sunrise-mod.toml"), hooks: ::integrateddynamics::hooks },
    // AOT：integratedtunnels 0.2.3（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/integratedtunnels/sunrise-mod.toml"), hooks: ::integratedtunnels::hooks },
    // AOT：inventory_blur 1.0.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/inventory_blur/sunrise-mod.toml"), hooks: ::mod_inventory_blur::hooks },
    // AOT：ironjetpacks 0.2.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/ironjetpacks/sunrise-mod.toml"), hooks: ::horizon_ironjetpacks::hooks },
    // AOT：item_scroller 0.5.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/item_scroller/sunrise-mod.toml"), hooks: ::item_scroller::hooks },
    // AOT：itemtooltip 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/itemtooltip/sunrise-mod.toml"), hooks: ::mod_itemtooltip::hooks },
    // AOT：jade_horizon 0.1.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/jade_horizon/sunrise-mod.toml"), hooks: ::mod_jade_horizon::hooks },
    // AOT：justdirethings 0.2.3（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/justdirethings/sunrise-mod.toml"), hooks: ::mod_justdirethings::hooks },
    // AOT：keystrokes 3.0.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/keystrokes/sunrise-mod.toml"), hooks: ::mod_keystrokes::hooks },
    // AOT：kidmode 0.11.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/kidmode/sunrise-mod.toml"), hooks: ::kidmode::hooks },
    // AOT：kotost_aura 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/kotost_aura/sunrise-mod.toml"), hooks: ::kotost_aura::hooks },
    // AOT：laserbridges 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/laserbridges/sunrise-mod.toml"), hooks: ::laserbridges::hooks },
    // AOT：laserio 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/laserio/sunrise-mod.toml"), hooks: ::laserio::hooks },
    // AOT：learnordie 0.1.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/learnordie/sunrise-mod.toml"), hooks: ::mod_learnordie::hooks },
    // AOT：little_big_redstone 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/little_big_redstone/sunrise-mod.toml"), hooks: ::little_big_redstone::hooks },
    // AOT：living_camera 2.0.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/living_camera/sunrise-mod.toml"), hooks: ::mod_living_camera::hooks },
    // AOT：living_hands 1.0.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/living_hands/sunrise-mod.toml"), hooks: ::mod_living_hands::hooks },
    // AOT：macro_keys 1.0.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/macro_keys/sunrise-mod.toml"), hooks: ::mod_macro_keys::hooks },
    // AOT：map_preview 2.0.7（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/map_preview/sunrise-mod.toml"), hooks: ::mod_map_preview::hooks },
    // AOT：measurements 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/measurements/sunrise-mod.toml"), hooks: ::measurements::hooks },
    // AOT：mekanism 0.2.13（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/mekanism/sunrise-mod.toml"), hooks: ::mekanism::hooks },
    // AOT：mekanismcovers 0.2.3（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/mekanismcovers/sunrise-mod.toml"), hooks: ::mekanismcovers::hooks },
    // AOT：mekanismgenerators 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/mekanismgenerators/sunrise-mod.toml"), hooks: ::mekanismgenerators::hooks },
    // AOT：mekanismtools 0.2.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/mekanismtools/sunrise-mod.toml"), hooks: ::mekanismtools::hooks },
    // AOT：mekmm 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/mekmm/sunrise-mod.toml"), hooks: ::mekmm::hooks },
    // AOT：minecolonies 0.2.7（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/minecolonies/sunrise-mod.toml"), hooks: ::mod_minecolonies::hooks },
    // AOT：minelights 2.4.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/minelights/sunrise-mod.toml"), hooks: ::minelights_horizon::hooks },
    // AOT：minimap_worldmap_waypoints_reworked 0.7.9（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/minimap_worldmap_waypoints_reworked/sunrise-mod.toml"), hooks: ::minimap_worldmap_waypoints_reworked::hooks },
    // AOT：mininggadgets 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/mininggadgets/sunrise-mod.toml"), hooks: ::mininggadgets::hooks },
    // AOT：modern_industrialization 0.2.3（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/modern_industrialization/sunrise-mod.toml"), hooks: ::modern_industrialization::hooks },
    // AOT：moderndynamics 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/moderndynamics/sunrise-mod.toml"), hooks: ::moderndynamics::hooks },
    // AOT：modularrouters 0.2.17（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/modularrouters/sunrise-mod.toml"), hooks: ::modularrouters::hooks },
    // AOT：more_chat_history 0.3.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/more_chat_history/sunrise-mod.toml"), hooks: ::mod_more_chat_history::hooks },
    // AOT：moredragoneggs 0.2.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/moredragoneggs/sunrise-mod.toml"), hooks: ::moredragoneggs::hooks },
    // AOT：morered 0.2.3（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/morered/sunrise-mod.toml"), hooks: ::morered::hooks },
    // AOT：mysticalagradditions 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/mysticalagradditions/sunrise-mod.toml"), hooks: ::mysticalagradditions::hooks },
    // AOT：mysticalagriculture 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/mysticalagriculture/sunrise-mod.toml"), hooks: ::mysticalagriculture::hooks },
    // AOT：naturesaura 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/naturesaura/sunrise-mod.toml"), hooks: ::naturesaura::hooks },
    // AOT：neovitae 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/neovitae/sunrise-mod.toml"), hooks: ::neovitae::hooks },
    // AOT：netfeez_aurora_lights 0.1.4（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/netfeez_aurora_lights/sunrise-mod.toml"), hooks: ::mod_aurora_lights::hooks },
    // AOT：obsidianequipmentrework 0.4.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/obsidianequipmentrework/sunrise-mod.toml"), hooks: ::mod_obsidianequipmentrework::hooks },
    // AOT：occultism 0.2.12（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/occultism/sunrise-mod.toml"), hooks: ::occultism::hooks },
    // AOT：oritech 0.2.13（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/oritech/sunrise-mod.toml"), hooks: ::oritech::hooks },
    // AOT：pneumaticcraft 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/pneumaticcraft/sunrise-mod.toml"), hooks: ::pneumaticcraft::hooks },
    // AOT：pocketstorage 0.2.5（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/pocketstorage/sunrise-mod.toml"), hooks: ::pocketstorage::hooks },
    // AOT：powah 0.2.16（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/powah/sunrise-mod.toml"), hooks: ::powah::hooks },
    // AOT：pvp_music 1.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/pvp_music/sunrise-mod.toml"), hooks: ::mod_pvp_music::hooks },
    // AOT：quarryplus 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/quarryplus/sunrise-mod.toml"), hooks: ::quarryplus::hooks },
    // AOT：radiantgear 0.4.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/radiantgear/sunrise-mod.toml"), hooks: ::mod_radiantgear::hooks },
    // AOT：rangedpumps 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/rangedpumps/sunrise-mod.toml"), hooks: ::mod_rangedpumps::hooks },
    // AOT：redstonepen 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/redstonepen/sunrise-mod.toml"), hooks: ::redstonepen::hooks },
    // AOT：refinedstorage 0.2.6（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/refinedstorage/sunrise-mod.toml"), hooks: ::refinedstorage::hooks },
    // AOT：refinedstorage_quartz_arsenal 0.2.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/refinedstorage_quartz_arsenal/sunrise-mod.toml"), hooks: ::refinedstorage_quartz_arsenal::hooks },
    // AOT：refinedtypes 0.1.5（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/refinedtypes/sunrise-mod.toml"), hooks: ::refinedtypes::hooks },
    // AOT：repeatable_trial_vaults 0.2.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/repeatable_trial_vaults/sunrise-mod.toml"), hooks: ::mod_repeatable_trial_vaults::hooks },
    // AOT：restrictions 0.2.3（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/restrictions/sunrise-mod.toml"), hooks: ::restrictions::hooks },
    // AOT：rftoolsbase 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/rftoolsbase/sunrise-mod.toml"), hooks: ::rftoolsbase::hooks },
    // AOT：rftoolsbuilder 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/rftoolsbuilder/sunrise-mod.toml"), hooks: ::rftoolsbuilder::hooks },
    // AOT：rftoolspower 0.1.7（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/rftoolspower/sunrise-mod.toml"), hooks: ::rftoolspower::hooks },
    // AOT：rftoolsstorage 0.2.5（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/rftoolsstorage/sunrise-mod.toml"), hooks: ::rftoolsstorage::hooks },
    // AOT：rftoolsutility 0.2.7（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/rftoolsutility/sunrise-mod.toml"), hooks: ::rftoolsutility::hooks },
    // AOT：right_click_crops 2.0.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/right_click_crops/sunrise-mod.toml"), hooks: ::mod_right_click_crops::hooks },
    // AOT：rootsclassic 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/rootsclassic/sunrise-mod.toml"), hooks: ::rootsclassic::hooks },
    // AOT：rreturn 0.1.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/rreturn/sunrise-mod.toml"), hooks: ::rreturn::hooks },
    // AOT：securitycraft 0.2.4（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/securitycraft/sunrise-mod.toml"), hooks: ::securitycraft::hooks },
    // AOT：server_flags 2.0.10（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/server_flags/sunrise-mod.toml"), hooks: ::mod_server_flags::hooks },
    // AOT：sfm 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sfm/sunrise-mod.toml"), hooks: ::sfm::hooks },
    // AOT：silentgear 0.2.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/silentgear/sunrise-mod.toml"), hooks: ::horizon_silentgear::hooks },
    // AOT：simplebackups 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/simplebackups/sunrise-mod.toml"), hooks: ::simplebackups::hooks },
    // AOT：skins_3d 2.0.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/skins_3d/sunrise-mod.toml"), hooks: ::mod_skins_3d::hooks },
    // AOT：skinsrestorer 1.0.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/skinsrestorer/sunrise-mod.toml"), hooks: ::skinsrestorer::hooks },
    // AOT：solcarrot 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/solcarrot/sunrise-mod.toml"), hooks: ::solcarrot::hooks },
    // AOT：sound_physics_remastered 1.0.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sound_physics_remastered/sunrise-mod.toml"), hooks: ::mod_sound_physics_remastered::hooks },
    // AOT：speedometer 1.0.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/speedometer/sunrise-mod.toml"), hooks: ::mod_speedometer::hooks },
    // AOT：spider_man 0.2.8（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/spider_man/sunrise-mod.toml"), hooks: ::spider_man::hooks },
    // AOT：statuseffectbars 1.0.0（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/statuseffectbars/sunrise-mod.toml"), hooks: ::horizon_mod_status_effect_bars::hooks },
    // AOT：stepcrafter 0.2.11（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/stepcrafter/sunrise-mod.toml"), hooks: ::stepcrafter::hooks },
    // AOT：storagedelight 0.2.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/storagedelight/sunrise-mod.toml"), hooks: ::storagedelight::hooks },
    // AOT：subsense 2.0.1（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/subsense/sunrise-mod.toml"), hooks: ::subsense::hooks },
    // AOT：sushigocrafting 0.2.2（horizon）
    BuiltInMod { manifest_toml: include_str!("../../../extras/mods/sushigocrafting/sunrise-mod.toml"), hooks: ::sushigocrafting::hooks },
];
