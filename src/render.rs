// Renderer + game state for MainCraftRust (wgpu 24).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use glam::{IVec3, Mat4, Vec3};
use wgpu::util::DeviceExt;
use winit::event::MouseButton;
use winit::keyboard::KeyCode;
use winit::window::{CursorGrabMode, Window};

use crate::atlas::{self, SkinColors, TILE};
use crate::block::*;
use crate::hud::{rgba, Hud, HudVertex};
use crate::items::{self, Inventory, ItemStack, ToolKind};
use crate::mesh::{self, MeshData, Vertex, CORNERS, DIRS, FACE_SHADE, FLAT_UV, SIDE_UV};
use crate::mobs::{self, Mob, MobSave};
use crate::noise::Rng;
use crate::player::{GameMode, Input, Player, PlayerSave, PLAYER_HALF_WIDTH, PLAYER_HEIGHT};
use crate::stream::{self, WorkerPool};
use crate::shaders;
use crate::sound::{Sfx, VolumeChannel};
use crate::villagers::{self, Villager};
use crate::npcs::{self, NpcKind, Wanderer};
use crate::world::{Dimension, World, CHUNK_SIZE, DAY_LENGTH, SAVE_FILE};

pub const RENDER_DISTANCE: i32 = 7;
const MSAA: u32 = 2;
const LINE_CAP: usize = 8192;
const HUD_CAP: usize = 60000;
const MOB_V_CAP: usize = 24000;
const MOB_I_CAP: usize = 36000;
const HAND_V_CAP: usize = 1024;
const HAND_I_CAP: usize = 1536;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    cam_pos: [f32; 4],
    sun_dir: [f32; 4],
    fog_color: [f32; 4],
    params: [f32; 4],
    screen: [f32; 4],
    fx: [f32; 4],
    shadow_vp: [[f32; 4]; 4],
    dim: [f32; 4],
    shader0: [f32; 4],
    shader1: [f32; 4],
    shader2: [f32; 4],
    season: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct LineVertex {
    pos: [f32; 3],
    color: [f32; 4],
}

struct GpuMesh {
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    count: u32,
    /// number of leading indices that cast sun shadows (solid cubes only)
    shadow_count: u32,
}

#[derive(Default)]
struct GpuChunk {
    opaque: Option<GpuMesh>,
    water: Option<GpuMesh>,
    /// world-space AABB of all vertices in this chunk, for frustum culling
    bounds: Option<([f32; 3], [f32; 3])>,
}

struct Particle {
    pos: Vec3,
    vel: Vec3,
    life: f32,
    max_life: f32,
    color: [f32; 4],
    gravity: f32,
}

/// In-progress mouse drag across inventory slots: LMB splits the stack evenly,
/// RMB places one item per highlighted slot.
#[derive(Clone, Debug)]
struct DragState {
    right: bool,
    start: UiSlot,
    slots: Vec<UiSlot>,
    moved: bool,
}

/// Active LAN multiplayer session: either hosting or joined to a host.
enum NetSession {
    Host { host: crate::net::Host },
    Client { client: crate::net::Client, id: u32 },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum UiAction {
    Play,
    NewWorld,
    Quit,
    Resume,
    SaveToMenu,
    OpenSkin,
    OpenWorlds,
    OpenMods,
    OpenSettings,
    OpenLan,
    LanJoin,
    LanBack,
    ToggleLan,
    DeathRespawn,
    DeathToMenu,
}

struct LoadingState {
    timer: f32,
    /// true when the loading screen should drop straight into gameplay (New World)
    to_game: bool,
}

/// Which inventory-style screen is open while `inventory_open` is true.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum InvUi {
    None,
    Survival { table: bool },
    Furnace((i32, i32, i32)),
    Chest((i32, i32, i32)),
    Creative,
    /// trading with a villager identified by (village region cell, villager index)
    Trade((i32, i32, u8)),
    /// portable 9-slot backpack
    Backpack,
    /// wandering caravan shop
    Caravan,
    /// anvil: enchant an item with amethyst shards
    Anvil,
    /// village quest board contracts
    Quests,
    /// dialogue with a wandering NPC
    Dialogue,
}

/// Clickable regions inside the open inventory / furnace UI.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum UiSlot {
    InvSlot(usize),
    CraftSlot(usize),
    CraftOutput,
    FurnaceSlot(u8),
    ChestSlot(u8),
    CreativeBlock(u8),
    CreativeUp,
    CreativeDown,
    AnvilSlot,
    AnvilEnchant(u8),
    QuestOffer(u8),
    QuestClaim,
    QuestAbandon,
    TradeOffer(usize),
    CaravanOffer(usize),
    ArmorSlot(usize),
    AccessorySlot(usize),
    RuneSlot(usize),
    AnvilReforge,
    SkillUp(u8),
    NpcChoice(u8),
    SkinColor(u8, u8),
    SkinDone,
    WorldLoad(usize),
    WorldNew(usize),
    WorldDelete(usize),
    WorldsBack,
    BackpackSlot(u8),
    GraphicsMsaaDown,
    GraphicsMsaaUp,
    GraphicsRdDown,
    GraphicsRdUp,
    GraphicsPresetDown,
    GraphicsPresetUp,
    GraphicsScaleDown,
    GraphicsScaleUp,
    GraphicsShadows,
    GraphicsParticlesDown,
    GraphicsParticlesUp,
    GraphicsFpsDown,
    GraphicsFpsUp,
    ModToggle(usize),
    ModUp(usize),
    ModDown(usize),
    ModsBack,
    SettingsBack,
}

/// A rideable minecart resting on rails.
struct Minecart {
    pos: Vec3,
    vel: Vec3,
    yaw: f32,
}

/// A fishing bobber cast into water.
struct FishingState {
    bobber: Vec3,
    wait: f32,
    window: f32,
    biting: bool,
    cast_from: Vec3,
}

/// A rideable boat floating on water.
struct Boat {
    pos: Vec3,
    vel: Vec3,
    yaw: f32,
    phase: f32,
    /// sailboat: faster and rendered with a mast + sail
    sail: bool,
}

/// A spell projectile in flight (fireball or ice lance).
struct SpellProjectile {
    pos: Vec3,
    vel: Vec3,
    spell: crate::magic::Spell,
    life: f32,
    trail: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThrownKind {
    Knife,
    Axe,
    Bomb,
    Smoke,
    Trident,
    Boomerang,
}

/// A thrown knife / axe / bomb in flight.
struct ThrownItem {
    pos: Vec3,
    vel: Vec3,
    kind: ThrownKind,
    life: f32,
    trail: f32,
}

/// A wandering trader caravan: a wagon pulled by a pack animal with two traders.
struct Caravan {
    pos: Vec3,
    dir: Vec3,
    yaw: f32,
    phase: f32,
    life: f32,
}

/// A falling meteor from a night shower.
struct Meteor {
    pos: Vec3,
    vel: Vec3,
    trail: f32,
}

/// A dropped item lying in the world.
struct ItemEntity {
    pos: Vec3,
    vel: Vec3,
    item: ItemStack,
    age: f32,
    pickup_delay: f32,
    on_ground: bool,
    /// shared-drop network id (0 = local only, e.g. single-player)
    net_id: u32,
}

const PLAYER_REACH: f32 = 6.0;
const ITEM_GRAVITY: f32 = 18.0;
const ITEM_PICKUP_RADIUS: f32 = 2.4;
const ITEM_LIFETIME: f32 = 300.0;

const LOADING_TIPS: [&str; 6] = [
    "TIP: HOLD SHIFT TO STOP AT LEDGES",
    "TIP: DOUBLE-TAP SPACE OR PRESS F TO FLY",
    "TIP: WATER FLOWS AND FILLS HOLES YOU DIG",
    "TIP: PRESS F3 FOR THE DEBUG OVERLAY",
    "TIP: THE WORLD IS SAVED AUTOMATICALLY EVERY 20 SECONDS",
    "TIP: 12 BIOMES, WATCHTOWERS AND PYRAMIDS AWAIT",
];

pub struct Renderer {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    depth_view: wgpu::TextureView,
    scene_msaa_view: Option<wgpu::TextureView>,
    scene_resolve_view: wgpu::TextureView,
    globals_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    scene_layout: wgpu::BindGroupLayout,
    scene_bind_group: wgpu::BindGroup,
    scene_plain_bg: wgpu::BindGroup,
    scene_sampler: wgpu::Sampler,
    /// half-resolution bloom chain
    bloom_layout: wgpu::BindGroupLayout,
    bloom_bright_pipeline: wgpu::RenderPipeline,
    bloom_h_pipeline: wgpu::RenderPipeline,
    bloom_v_pipeline: wgpu::RenderPipeline,
    bloom_a_view: wgpu::TextureView,
    bloom_b_view: wgpu::TextureView,
    bloom_a_bg: wgpu::BindGroup,
    bloom_b_bg: wgpu::BindGroup,
    sky_pipeline: wgpu::RenderPipeline,
    terrain_opaque: wgpu::RenderPipeline,
    terrain_water: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    hud_pipeline: wgpu::RenderPipeline,
    post_pipeline: wgpu::RenderPipeline,
    /// single-sample pipeline + resources for the 3D player preview in the inventory screen
    model_pipeline: wgpu::RenderPipeline,
    model_globals_buf: wgpu::Buffer,
    model_bind_group: wgpu::BindGroup,
    model_depth_view: wgpu::TextureView,
    model_vb: wgpu::Buffer,
    model_ib: wgpu::Buffer,
    model_verts: Vec<Vertex>,
    model_indices: Vec<u32>,
    /// sun shadow map resources
    shadow_view: wgpu::TextureView,
    shadow_sampler: wgpu::Sampler,
    shadow_globals_buf: wgpu::Buffer,
    shadow_bind_group: wgpu::BindGroup,
    shadow_pipeline: wgpu::RenderPipeline,
    sample_count: u32,

    line_buf: wgpu::Buffer,
    hud_buf: wgpu::Buffer,
    mob_vb: wgpu::Buffer,
    mob_ib: wgpu::Buffer,
    mob_v: Vec<Vertex>,
    mob_i: Vec<u32>,
    /// first-person viewmodel buffers (main pass only, never in the shadow map)
    hand_vb: wgpu::Buffer,
    hand_ib: wgpu::Buffer,
    hand_v: Vec<Vertex>,
    hand_i: Vec<u32>,
    line_scratch: Vec<LineVertex>,
    hud: Hud,
    ui_slots: Vec<(f32, f32, f32, f32, UiSlot)>,
    ui_hover_label: Option<String>,
    inv_ui: InvUi,
    held_stack: Option<ItemStack>,
    craft_grid: [Option<ItemStack>; 9],
    craft_result: Option<usize>,
    /// screen rectangle (pixels) where the 3D player preview is drawn
    preview_rect: Option<(f32, f32, f32, f32)>,
    preview_hover: (f32, f32),
    skin: SkinColors,
    atlas_data: Vec<u8>,
    atlas_tex: wgpu::Texture,
    in_skin_editor: bool,
    /// worlds menu (save slots) state
    in_worlds_menu: bool,
    in_mods_menu: bool,
    in_settings_menu: bool,
    in_achievements: bool,
    in_skills: bool,
    /// survival death screen state
    dead: bool,
    death_timer: f32,
    /// first-person viewmodel animation timers (swing on use/attack, raise after switching)
    hand_swing: f32,
    hand_equip: f32,
    hand_last: Option<(usize, u16)>,
    epoch: u8,
    current_slot: usize,
    world_slots: Vec<Option<crate::world::SaveMeta>>,
    worlds_delete_armed: Option<usize>,
    item_entities: Vec<ItemEntity>,
    minecarts: Vec<Minecart>,
    riding_cart: Option<usize>,
    fishing: Option<FishingState>,
    boats: Vec<Boat>,
    riding_boat: Option<usize>,
    riding_horse: Option<usize>,
    spell_projectiles: Vec<SpellProjectile>,
    spell_cooldown: f32,
    thrown: Vec<ThrownItem>,
    grapple_line: Option<(Vec3, Vec3, f32)>,
    grapple_cd: f32,
    parachute_timer: f32,
    raid_day: i64,
    raid_wave: u32,
    raid_timer: f32,
    raid_center: Option<Vec3>,
    /// wandering caravan event state
    caravan: Option<Caravan>,
    caravan_timer: f32,
    caravan_offers: Vec<(ItemStack, ItemStack, u8)>,
    /// wandering NPCs (merchants / hermits) and dialogue state
    wanderers: Vec<Wanderer>,
    wander_spawn_timer: f32,
    wander_event_cd: f32,
    dialogue_npc: Option<usize>,
    dialogue_line: String,
    shop_title: String,
    npc_task: Option<(ItemStack, ItemStack)>,
    /// meteor shower event state
    meteors: Vec<Meteor>,
    meteor_day: i64,
    meteor_shower_left: u32,
    meteor_spawn_timer: f32,
    /// creative catalog scroll offset (first visible row)
    creative_scroll: usize,
    /// item currently placed on the anvil
    anvil_item: Option<ItemStack>,
    /// shaderpack state (K cycles through packs in the shaderpacks/ folder)
    shader_dir: String,
    shader_packs: Vec<crate::shaderpacks::ShaderPack>,
    shader_pack_idx: usize,
    shader_params: crate::shaderpacks::PostParams,
    /// quest board currently open (offers are deterministic from its position)
    open_quest_pos: (i32, i32, i32),
    /// LAN multiplayer state
    net: Option<NetSession>,
    remote_players: Vec<crate::net::NetPlayer>,
    chat_open: bool,
    chat_input: String,
    chat_log: Vec<(String, f32)>,
    in_lan_menu: bool,
    lan_addr: String,
    lan_error: Option<String>,
    net_tick: f32,
    mob_sync_tick: f32,
    /// last chest snapshot sent/synced while a chest UI is open
    last_chest_pos: Option<(i32, i32, i32)>,
    last_chest_net: Vec<Option<crate::net::NetStack>>,
    chest_sync_ready: bool,
    /// last quest state broadcast/sent in LAN
    last_quest_net: Option<(u32, Option<crate::net::QuestNet>)>,
    /// host-assigned id for the next shared item drop
    next_item_id: u32,
    hud_vp: Mat4,
    /// active click-drag across inventory slots
    drag: Option<DragState>,
    /// chunk streaming scan throttle + last player chunk
    chunk_scan_timer: f32,
    last_chunk: Option<(i32, i32)>,
    /// pressure plate refresh throttle
    plate_timer: f32,
    /// auto-perf cooldown and sustained-low-fps streak
    auto_perf_cooldown: f32,
    low_fps_streak: u32,
    /// random world event state: sandstorm, washed-ashore chest, village festival
    sandstorm_left: f32,
    sandstorm_cd: f32,
    /// volcanic ashfall and wild-bloom events
    ashfall_left: f32,
    ashfall_cd: f32,
    bloom_left: f32,
    bloom_cd: f32,
    bloom_tick: f32,
    /// sea events: fishing frenzy and message-in-a-bottle
    frenzy_left: f32,
    frenzy_cd: f32,
    bottle_cd: f32,
    shadow_frame: bool,
    /// automation scan timers (hoppers/conveyors every 0.2 s, crop machines every 1.2 s)
    auto_tick: f32,
    auto_crop_tick: f32,
    /// winter weather: hail exposure timer, seasonal ice scan timer, winter gift cooldown
    hail_timer: f32,
    ice_tick: f32,
    gift_cd: f32,
    /// combat trial state (trial altar waves)
    trial_wave: u8,
    trial_timer: f32,
    trial_center: Option<Vec3>,
    trial_cd: f32,
    beach_chest_cd: f32,
    festival_cd: f32,
    festival_left: f32,
    festival_center: Vec3,
    festival_burst_timer: f32,
    /// skeleton arrows in flight (transient, not saved)
    arrows: Vec<mobs::Arrow>,
    right_click_pressed: bool,
    break_need_hint: Option<&'static str>,
    tile_colors: Vec<[f32; 3]>,

    pub world: World,
    pub player: Player,
    pub mobs: Vec<Mob>,
    mob_rng: Rng,
    spawn_timer: f32,
    /// timer for dungeon monster spawners near the player
    spawner_timer: f32,
    /// timer for cave-dweller spawning in dark underground pockets near the player
    cave_spawn_timer: f32,
    attack_cooldown: f32,
    visit_lock: f32,
    pool: WorkerPool,
    gen_inflight: HashSet<(i32, i32)>,
    mesh_inflight: HashSet<(i32, i32)>,
    gpu_chunks: HashMap<(i32, i32), GpuChunk>,

    pub playing: bool,
    pub inventory_open: bool,
    pub debug: bool,
    in_menu: bool,
    loading: Option<LoadingState>,
    fade: f32,
    world_id: u64,
    menu_buttons: Vec<(f32, f32, f32, f32, UiAction)>,
    menu_hover: Option<UiAction>,
    /// MCR_SMOKE_SECS: run unattended for N seconds, save and exit (smoke test hook)
    smoke_remaining: Option<f32>,
    smoke_hop: bool,
    smoke_hop_t: f32,
    smoke_frames: u32,
    smoke_total_ms: f32,
    smoke_max_ms: f32,
    smoke_slow_frames: u32,
    smoke_wait_ms: f32,
    smoke_work_max_ms: f32,
    smoke_buckets: [u32; 6],
    last_wait_ms: f32,
    frame_ms_hist: std::collections::VecDeque<f32>,
    frame_ms_avg: f32,
    frame_ms_max: f32,
    /// display refresh period (seconds) and the smoothed simulation step
    frame_period: f32,
    /// true when presenting through a Mailbox swapchain (frame pacing is done on the CPU side)
    pace_mailbox: bool,
    sim_hist: std::collections::VecDeque<f32>,
    last_sim_dt: f32,
    smoke_sim_dev_sum: f32,
    smoke_sim_dev_max: f32,
    keys: HashSet<KeyCode>,
    mouse_left: bool,
    mouse_right: bool,
    prev_jump: bool,
    jump_pressed: bool,
    place_cooldown: f32,
    breaking: Option<IVec3>,
    break_progress: f32,
    last_space_press: Option<Instant>,
    cursor_pos: (f32, f32),
    size: (u32, u32),
    aspect: f32,

    particles: Vec<Particle>,
    ambient_timer: f32,
    tick: f32,
    fps_timer: f32,
    fps_frames: u32,
    fps: f32,
    save_timer: f32,
    toast: Option<(String, f32)>,
    debug_target: Option<(String, IVec3)>,
    debug_mob: Option<(String, f32, f32)>,
    pub loaded_from_save: bool,
    break_particles_pending: Option<(IVec3, u8)>,
    audio: crate::sound::AudioEngine,
    prev_health: f32,
    prev_on_ground: bool,
    prev_in_water: bool,
    prev_vel_y: f32,
    foot_accum: f32,
    swim_accum: f32,
    mob_ambient_timer: f32,
    mining_sfx_timer: f32,
    env_timer: f32,
    underground: bool,
    near_water: bool,
    pause_sliders: Vec<(f32, f32, f32, f32, VolumeChannel)>,
    sound_drag: Option<VolumeChannel>,
    villagers: Vec<Villager>,
    /// villages (region cells) whose inhabitants are currently spawned (keeps dead villages dead)
    villager_villages: HashSet<(i32, i32)>,
    villager_timer: f32,
    /// redstone-2 device tick timers: proximity sensor scan and spike trap damage cooldown
    sensor_timer: f32,
    spike_cd: f32,
    /// player burning after lava contact (seconds left), burn tick cooldown, lava touch cooldown
    player_burn: f32,
    player_burn_tick: f32,
    player_lava_hit: f32,
    /// bow charging state
    bow_charge: f32,
    bow_charging: bool,
    bow_shot_cooldown: f32,
    /// thunderstorm: countdown to the next lightning strike and decaying flash
    lightning_timer: f32,
    lightning_flash: f32,
    /// last Overworld season index seen (0..3) for season-change toast/achievement
    last_season: u8,
    /// the other dimension (lazily created when first teleporting)
    other_world: Option<World>,
    portal_timer: f32,
    portal_cooldown: f32,
    render_dist: i32,
    render_scale: f32,
    prof_tex: f32,
    prof_enc: f32,
    prof_sub: f32,
    prof_pres: f32,
    prof_n: u32,
    prof_draws: u32,
    prof_indices: u32,
}

impl Renderer {
    pub async fn new(window: Arc<Window>) -> Result<Self, String> {
        let size = window.inner_size();
        let width = size.width.max(1);
        let height = size.height.max(1);

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..Default::default()
        });
        let surface = instance.create_surface(window.clone()).map_err(|e| format!("create_surface: {e}"))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| "no suitable GPU adapter".to_string())?;
        let info = adapter.get_info();
        let refresh_hz = window
            .current_monitor()
            .and_then(|m| m.refresh_rate_millihertz())
            .map(|m| m as f32 / 1000.0)
            .filter(|hz| *hz >= 24.0 && *hz <= 500.0)
            .unwrap_or(60.0);
        let frame_period = 1.0 / refresh_hz;
        log::info!("GPU: {} ({:?}) display {:.2} Hz", info.name, info.backend, refresh_hz);
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("maincraftrust"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::default(),
                    memory_hints: wgpu::MemoryHints::default(),
                },
                None,
            )
            .await
            .map_err(|e| format!("request_device: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        log::info!("present modes: {:?}", caps.present_modes);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| matches!(f, wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm))
            .unwrap_or(caps.formats[0]);
        // MCR_PRESENT: fifo (default) | relaxed | mailbox | immediate (silently falls back to fifo)
        let want_mode = std::env::var("MCR_PRESENT").unwrap_or_default().to_ascii_lowercase();
        let supported = |m: wgpu::PresentMode| caps.present_modes.contains(&m);
        let present_mode = match want_mode.as_str() {
            "relaxed" if supported(wgpu::PresentMode::FifoRelaxed) => wgpu::PresentMode::FifoRelaxed,
            "mailbox" if supported(wgpu::PresentMode::Mailbox) => wgpu::PresentMode::Mailbox,
            "immediate" if supported(wgpu::PresentMode::Immediate) => wgpu::PresentMode::Immediate,
            // Mailbox + CPU pacing is the default: FIFO on Windows gave a bursty 6/6/36 ms
            // present cadence that showed up as judder even at 60 fps.
            _ if supported(wgpu::PresentMode::Mailbox) => wgpu::PresentMode::Mailbox,
            _ => wgpu::PresentMode::Fifo,
        };
        let start_settings = crate::sound::SoundSettings::load(crate::sound::SETTINGS_FILE);
        let shader_dir = crate::shaderpacks::default_dir();
        let (shader_packs, shader_pack_idx, shader_params) = crate::shaderpacks::init(&shader_dir);
        let start_scale = std::env::var("MCR_SCALE")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .map(|v| v.clamp(0.4, 1.0))
            .unwrap_or(start_settings.graphics_scale());
        let mut config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: ((width as f32 * start_scale) as u32).max(64),
            height: ((height as f32 * start_scale) as u32).max(64),
            present_mode,
            desired_maximum_frame_latency: 1,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
        };
        // clamp to supported size
        let max_dim = device.limits().max_texture_dimension_2d;
        config.width = config.width.min(max_dim);
        config.height = config.height.min(max_dim);
        surface.configure(&device, &config);
        let msaa_req = std::env::var("MCR_MSAA")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(start_settings.graphics_msaa());
        let msaa_req = match msaa_req {
            1 => 1,
            4 => 4,
            _ => 2,
        };
        // not every adapter/device supports 2x MSAA on Depth32Float; without the
        // TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES feature only 1x and 4x are guaranteed
        let depth_flags = adapter.get_texture_format_features(wgpu::TextureFormat::Depth32Float).flags;
        let color_flags = adapter.get_texture_format_features(wgpu::TextureFormat::Rgba8Unorm).flags;
        let adapter_specific = device
            .features()
            .contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES);
        let msaa_supported = |n: u32| {
            if n <= 1 {
                true
            } else if adapter_specific {
                depth_flags.sample_count_supported(n) && color_flags.sample_count_supported(n)
            } else {
                n == 4
            }
        };
        let mut sample_count = if msaa_req > 1 { msaa_req } else { 1 };
        if !msaa_supported(sample_count) {
            sample_count = [4u32, 2, 1]
                .into_iter()
                .find(|&n| n <= msaa_req && msaa_supported(n))
                .unwrap_or(1);
        }
        log::info!("MSAA requested {}x, using {}x", msaa_req, sample_count);
        let (depth_view, scene_msaa_view, scene_resolve_view) = create_targets(&device, &config, sample_count);

        // scene texture layout (post-processing input: scene + bloom)
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scene_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
            ],
        });
        let scene_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("scene_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let bloom_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let (bloom_a_view, bloom_b_view) = create_bloom_targets(&device, &config);
        let scene_bind_group = make_scene_bind_group(&device, &scene_layout, &scene_resolve_view, &bloom_a_view, &scene_sampler);
        let scene_plain_bg = make_bloom_bind_group(&device, &bloom_layout, &scene_resolve_view, &scene_sampler);
        let bloom_a_bg = make_bloom_bind_group(&device, &bloom_layout, &bloom_a_view, &scene_sampler);
        let bloom_b_bg = make_bloom_bind_group(&device, &bloom_layout, &bloom_b_view, &scene_sampler);

        // ---- atlas texture (player skin tiles painted with the chosen colours) ----
        let skin_loaded = load_skin();
        let mut atlas_data = atlas::build_atlas();
        atlas::paint_mod_tiles(&mut atlas_data);
        atlas::paint_player_tiles(&mut atlas_data, &skin_loaded);
        atlas::apply_mod_textures(&mut atlas_data);
        let atlas_tex_owned = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("atlas"),
            size: wgpu::Extent3d { width: atlas::SIZE as u32, height: atlas::SIZE as u32, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let atlas_tex = &atlas_tex_owned;
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &atlas_tex_owned,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &atlas_data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some((atlas::SIZE * 4) as u32),
                rows_per_image: Some(atlas::SIZE as u32),
            },
            wgpu::Extent3d { width: atlas::SIZE as u32, height: atlas::SIZE as u32, depth_or_array_layers: 1 },
        );
        let atlas_view = atlas_tex_owned.create_view(&Default::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("atlas_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        // ---- sun shadow map (1024x1024 depth, compared in the terrain shader with 2x2 PCF) ----
        let shadow_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow_map"),
            size: wgpu::Extent3d { width: 512, height: 512, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_view = shadow_tex.create_view(&Default::default());
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });

        let globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow_globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow_globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals_bind_group"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&atlas_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&shadow_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&shadow_sampler) },
            ],
        });
        // the shadow pass only needs the shadow camera uniform: it must NOT bind the shadow map itself
        // (a texture cannot be both a depth attachment and a bound resource in the same pass)
        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow_layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let shadow_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow_bind_group"),
            layout: &shadow_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: shadow_globals_buf.as_entire_binding() }],
        });
        let shadow_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow_pipeline_layout"),
            bind_group_layouts: &[&shadow_layout],
            push_constant_ranges: &[],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pipeline_layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        // ---- shaders ----
        let make_shader = |body: &str, label: &str| -> wgpu::ShaderModule {
            let src = format!("{}\n{}", shaders::GLOBALS_WGSL, body);
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(src.into()),
            })
        };
        let terrain_mod = make_shader(shaders::TERRAIN_WGSL, "terrain");
        let sky_mod = make_shader(shaders::SKY_WGSL, "sky");
        let line_mod = make_shader(shaders::LINE_WGSL, "line");
        let hud_mod = make_shader(shaders::HUD_WGSL, "hud");
        let post_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("post"),
            source: wgpu::ShaderSource::Wgsl(shaders::POST_WGSL.into()),
        });
        let bloom_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bloom"),
            source: wgpu::ShaderSource::Wgsl(shaders::BLOOM_WGSL.into()),
        });

        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 12, shader_location: 1 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 20, shader_location: 2 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 24, shader_location: 3 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 28, shader_location: 4 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 32, shader_location: 5 },
            ],
        };
        let line_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<LineVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 12, shader_location: 1 },
            ],
        };
        let hud_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<HudVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 8, shader_location: 1 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 2 },
            ],
        };

        // main pass renders into the offscreen scene texture; only the post pass writes the swapchain
        let scene_format = wgpu::TextureFormat::Rgba8Unorm;
        // sky is drawn after opaque terrain with early-z: only pixels still at far depth shade
        let sky_pipeline = make_pipeline(
            &device, &pipeline_layout, &sky_mod, "vs_sky", "fs_sky", None,
            wgpu::PrimitiveTopology::TriangleList, None, false, wgpu::CompareFunction::LessEqual, None, sample_count, scene_format,
        );
        let terrain_opaque = make_pipeline(
            &device, &pipeline_layout, &terrain_mod, "vs_terrain", "fs_opaque", Some(vertex_layout.clone()),
            wgpu::PrimitiveTopology::TriangleList, Some(wgpu::Face::Back), true, wgpu::CompareFunction::Less, None, sample_count, scene_format,
        );
        let terrain_water = make_pipeline(
            &device, &pipeline_layout, &terrain_mod, "vs_terrain", "fs_water", Some(vertex_layout.clone()),
            wgpu::PrimitiveTopology::TriangleList, None, false, wgpu::CompareFunction::Less, Some(wgpu::BlendState::ALPHA_BLENDING), sample_count, scene_format,
        );
        let line_pipeline = make_pipeline(
            &device, &pipeline_layout, &line_mod, "vs_line", "fs_line", Some(line_layout),
            wgpu::PrimitiveTopology::LineList, None, false, wgpu::CompareFunction::LessEqual, Some(wgpu::BlendState::ALPHA_BLENDING), sample_count, scene_format,
        );
        let hud_pipeline = make_pipeline(
            &device, &pipeline_layout, &hud_mod, "vs_hud", "fs_hud", Some(hud_layout),
            wgpu::PrimitiveTopology::TriangleList, None, false, wgpu::CompareFunction::Always, Some(wgpu::BlendState::ALPHA_BLENDING), sample_count, scene_format,
        );
        let post_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("post_layout"),
            bind_group_layouts: &[&bind_group_layout, &scene_layout],
            push_constant_ranges: &[],
        });
        let post_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("post"),
            layout: Some(&post_layout),
            vertex: wgpu::VertexState {
                module: &post_mod,
                entry_point: Some("vs_post"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState { count: 1, mask: !0, alpha_to_coverage_enabled: false },
            fragment: Some(wgpu::FragmentState {
                module: &post_mod,
                entry_point: Some("fs_post"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview: None,
            cache: None,
        });
        // bloom chain pipelines (bright extract + separable blur H/V)
        let bloom_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bloom_pipeline_layout"),
            bind_group_layouts: &[&bloom_layout],
            push_constant_ranges: &[],
        });
        let make_bloom_pipeline = |fs: &str, label: &str| -> wgpu::RenderPipeline {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&bloom_pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &bloom_mod,
                    entry_point: Some("vs_bloom"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    strip_index_format: None,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    unclipped_depth: false,
                    polygon_mode: wgpu::PolygonMode::Fill,
                    conservative: false,
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState { count: 1, mask: !0, alpha_to_coverage_enabled: false },
                fragment: Some(wgpu::FragmentState {
                    module: &bloom_mod,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview: None,
                cache: None,
            })
        };
        let bloom_bright_pipeline = make_bloom_pipeline("fs_bright", "bloom_bright");
        let bloom_h_pipeline = make_bloom_pipeline("fs_blur_h", "bloom_h");
        let bloom_v_pipeline = make_bloom_pipeline("fs_blur_v", "bloom_v");
        // depth-only pipeline for the sun shadow map pass (no fragment shader, slope-scaled bias)
        let shadow_buffers = vec![vertex_layout.clone()];
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow"),
            layout: Some(&shadow_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &terrain_mod,
                entry_point: Some("vs_terrain"),
                compilation_options: Default::default(),
                buffers: &shadow_buffers,
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 },
            }),
            multisample: wgpu::MultisampleState { count: 1, mask: !0, alpha_to_coverage_enabled: false },
            fragment: None,
            multiview: None,
            cache: None,
        });
        // single-sample copy of the terrain pipeline for the inventory character preview
        let model_pipeline = make_pipeline(
            &device, &pipeline_layout, &terrain_mod, "vs_terrain", "fs_opaque", Some(vertex_layout),
            wgpu::PrimitiveTopology::TriangleList, Some(wgpu::Face::Back), true, wgpu::CompareFunction::Less, None, 1, scene_format,
        );

        let line_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lines"),
            size: (LINE_CAP * std::mem::size_of::<LineVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hud_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hud"),
            size: (HUD_CAP * std::mem::size_of::<HudVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mob_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mob_vb"),
            size: (MOB_V_CAP * std::mem::size_of::<Vertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mob_ib = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mob_ib"),
            size: (MOB_I_CAP * std::mem::size_of::<u32>()) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hand_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hand_vb"),
            size: (HAND_V_CAP * std::mem::size_of::<Vertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hand_ib = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hand_ib"),
            size: (HAND_I_CAP * std::mem::size_of::<u32>()) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let model_globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("model_globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let model_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("model_bind_group"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: model_globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&atlas_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&shadow_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&shadow_sampler) },
            ],
        });
        let model_depth_view = create_model_depth(&device, &config);
        let model_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("model_vb"),
            size: (1024 * std::mem::size_of::<Vertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let model_ib = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("model_ib"),
            size: (1536 * std::mem::size_of::<u32>()) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // average tile colors for particles
        let mut tile_colors = vec![[0.5f32, 0.5, 0.5]; 256];
        for tile in 0..256usize {
            let mut acc = [0.0f32; 3];
            let mut n = 0.0f32;
            let col = tile % atlas::COLS;
            let row = tile / atlas::COLS;
            for py in 0..TILE {
                for px in 0..TILE {
                    let x = col * TILE + px;
                    let y = row * TILE + py;
                    let i = (y * atlas::SIZE + x) * 4;
                    if atlas_data[i + 3] > 100 {
                        acc[0] += atlas_data[i] as f32 / 255.0;
                        acc[1] += atlas_data[i + 1] as f32 / 255.0;
                        acc[2] += atlas_data[i + 2] as f32 / 255.0;
                        n += 1.0;
                    }
                }
            }
            if n > 0.0 {
                tile_colors[tile] = [acc[0] / n, acc[1] / n, acc[2] / n];
            }
        }

        // ---- world & player: pick the most recently modified save slot ----
        let mut current_slot = 0usize;
        let mut best_mod: Option<std::time::SystemTime> = None;
        for sl in 0..crate::world::SAVE_SLOTS {
            if let Some(m) = crate::world::peek_save(&crate::world::slot_path(sl)) {
                let mt = m.modified.unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                if best_mod.map_or(true, |b| mt > b) {
                    best_mod = Some(mt);
                    current_slot = sl;
                }
            }
        }
        let loaded = World::load_full(&crate::world::slot_path(current_slot));
        let (world, player, loaded_from_save, saved_mobs, other_world) = match loaded {
            Some((world, save, mobs, other)) => {
                let mut p = Player::new(save.spawn);
                save.apply(&mut p);
                (world, p, true, mobs, other)
            }
            None => {
                let seed = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u32).unwrap_or(12345);
                let mut world = World::new(seed);
                let p = Self::fresh_player(&mut world);
                (world, p, false, Vec::new(), None)
            }
        };
        let pool = WorkerPool::new();
        let mut renderer = Self {
            window,
            surface,
            device,
            queue,
            config,
            depth_view,
            scene_msaa_view,
            scene_resolve_view,
            globals_buf,
            bind_group,
            scene_layout,
            scene_bind_group,
            scene_sampler,
            sky_pipeline,
            terrain_opaque,
            terrain_water,
            line_pipeline,
            hud_pipeline,
            post_pipeline,
            model_pipeline,
            model_globals_buf,
            model_bind_group,
            model_depth_view,
            model_vb,
            model_ib,
            model_verts: Vec::with_capacity(256),
            model_indices: Vec::with_capacity(384),
            shadow_view,
            shadow_sampler,
            shadow_globals_buf,
            shadow_bind_group,
            shadow_pipeline,
            scene_plain_bg,
            bloom_layout,
            bloom_bright_pipeline,
            bloom_h_pipeline,
            bloom_v_pipeline,
            bloom_a_view,
            bloom_b_view,
            bloom_a_bg,
            bloom_b_bg,
            sample_count,
            line_buf,
            hud_buf,
            mob_vb,
            mob_ib,
            mob_v: Vec::with_capacity(MOB_V_CAP),
            mob_i: Vec::with_capacity(MOB_I_CAP),
            hand_vb,
            hand_ib,
            hand_v: Vec::with_capacity(HAND_V_CAP),
            hand_i: Vec::with_capacity(HAND_I_CAP),
            line_scratch: Vec::with_capacity(LINE_CAP),
            hud: Hud::new(width as f32, height as f32),
            ui_slots: Vec::new(),
            ui_hover_label: None,
            inv_ui: InvUi::None,
            held_stack: None,
            craft_grid: [None; 9],
            craft_result: None,
            preview_rect: None,
            preview_hover: (0.0, 0.0),
            skin: skin_loaded,
            atlas_data,
            atlas_tex: atlas_tex_owned,
            in_skin_editor: false,
            in_worlds_menu: false,
            in_mods_menu: false,
            in_settings_menu: false,
            in_achievements: false,
            in_skills: false,
            dead: false,
            death_timer: 0.0,
            hand_swing: 0.0,
            hand_equip: 0.0,
            hand_last: None,
            epoch: 0,
            current_slot,
            world_slots: Vec::new(),
            worlds_delete_armed: None,
            item_entities: Vec::new(),
            minecarts: Vec::new(),
            riding_cart: None,
            fishing: None,
            boats: Vec::new(),
            riding_boat: None,
            riding_horse: None,
            spell_projectiles: Vec::new(),
            spell_cooldown: 0.0,
            thrown: Vec::new(),
            grapple_line: None,
            grapple_cd: 0.0,
            parachute_timer: 0.0,
            raid_day: -1,
            raid_wave: 0,
            raid_timer: 0.0,
            raid_center: None,
            caravan: None,
            caravan_timer: 90.0,
            caravan_offers: Vec::new(),
            wanderers: Vec::new(),
            wander_spawn_timer: 0.5,
            wander_event_cd: 180.0,
            dialogue_npc: None,
            dialogue_line: String::new(),
            shop_title: "WANDERING CARAVAN".to_string(),
            npc_task: None,
            meteors: Vec::new(),
            meteor_day: -1,
            meteor_shower_left: 0,
            meteor_spawn_timer: 0.0,
            creative_scroll: 0,
            anvil_item: None,
            drag: None,
            chunk_scan_timer: 0.0,
            last_chunk: None,
            plate_timer: 0.0,
            auto_perf_cooldown: 0.0,
            low_fps_streak: 0,
            sandstorm_left: 0.0,
            sandstorm_cd: 80.0,
            ashfall_left: 0.0,
            ashfall_cd: 120.0,
            bloom_left: 0.0,
            bloom_cd: 140.0,
            bloom_tick: 0.0,
            frenzy_left: 0.0,
            frenzy_cd: 140.0,
            bottle_cd: 90.0,
            shadow_frame: true,
            auto_tick: 0.0,
            auto_crop_tick: 0.0,
            hail_timer: 0.0,
            ice_tick: 0.0,
            gift_cd: 200.0,
            trial_wave: 0,
            trial_timer: 0.0,
            trial_center: None,
            trial_cd: 0.0,
            beach_chest_cd: 120.0,
            festival_cd: 160.0,
            festival_left: 0.0,
            festival_center: Vec3::ZERO,
            festival_burst_timer: 0.0,
            arrows: Vec::new(),
            right_click_pressed: false,
            break_need_hint: None,
            tile_colors,
            world,
            player,
            mobs: Vec::new(),
            mob_rng: Rng::new(0x51ED5EED),
            spawn_timer: 0.0,
            spawner_timer: 0.0,
            cave_spawn_timer: 0.0,
            attack_cooldown: 0.0,
            visit_lock: 0.0,
            pool,
            gen_inflight: HashSet::new(),
            mesh_inflight: HashSet::new(),
            gpu_chunks: HashMap::new(),
            playing: false,
            inventory_open: false,
            debug: false,
            in_menu: false,
            loading: None,
            fade: 0.0,
            world_id: 1,
            menu_buttons: Vec::new(),
            menu_hover: None,
            smoke_remaining: std::env::var("MCR_SMOKE_SECS").ok().and_then(|s| s.parse::<f32>().ok()),
            smoke_hop: std::env::var("MCR_SMOKE_HOP").is_ok(),
            smoke_hop_t: 0.0,
            smoke_frames: 0,
            smoke_total_ms: 0.0,
            smoke_max_ms: 0.0,
            smoke_slow_frames: 0,
            smoke_wait_ms: 0.0,
            smoke_work_max_ms: 0.0,
            smoke_buckets: [0; 6],
            last_wait_ms: 0.0,
            frame_ms_hist: std::collections::VecDeque::with_capacity(128),
            frame_ms_avg: 0.0,
            frame_ms_max: 0.0,
            frame_period,
            pace_mailbox: present_mode == wgpu::PresentMode::Mailbox,
            sim_hist: std::collections::VecDeque::from(vec![frame_period; 30]),
            last_sim_dt: frame_period,
            smoke_sim_dev_sum: 0.0,
            smoke_sim_dev_max: 0.0,
            keys: HashSet::new(),
            mouse_left: false,
            mouse_right: false,
            prev_jump: false,
            jump_pressed: false,
            place_cooldown: 0.0,
            breaking: None,
            break_progress: 0.0,
            last_space_press: None,
            cursor_pos: (width as f32 * 0.5, height as f32 * 0.5),
            size: (width, height),
            aspect: width as f32 / height as f32,
            particles: Vec::new(),
            ambient_timer: 0.0,
            tick: 0.0,
            fps_timer: 0.0,
            fps_frames: 0,
            fps: 0.0,
            save_timer: 0.0,
            toast: None,
            debug_target: None,
            debug_mob: None,
            loaded_from_save,
            shader_dir,
            shader_packs,
            shader_pack_idx,
            shader_params,
            open_quest_pos: (0, 0, 0),
            net: None,
            remote_players: Vec::new(),
            chat_open: false,
            chat_input: String::new(),
            chat_log: Vec::new(),
            in_lan_menu: false,
            lan_addr: "127.0.0.1:25565".to_string(),
            lan_error: None,
            net_tick: 0.0,
            mob_sync_tick: 0.0,
            last_chest_pos: None,
            last_chest_net: Vec::new(),
            chest_sync_ready: false,
            last_quest_net: None,
            next_item_id: 1,
            hud_vp: Mat4::IDENTITY,
            break_particles_pending: None,
            audio: crate::sound::AudioEngine::new(),
            prev_health: 20.0,
            prev_on_ground: false,
            prev_in_water: false,
            prev_vel_y: 0.0,
            foot_accum: 0.0,
            swim_accum: 0.0,
            mob_ambient_timer: 2.0,
            mining_sfx_timer: 0.0,
            env_timer: 0.0,
            underground: false,
            near_water: false,
            pause_sliders: Vec::new(),
            sound_drag: None,
            villagers: Vec::new(),
            villager_villages: HashSet::new(),
            villager_timer: 0.0,
            sensor_timer: 0.0,
            spike_cd: 0.0,
            player_burn: 0.0,
            player_burn_tick: 0.0,
            player_lava_hit: 0.0,
            bow_charge: 0.0,
            bow_charging: false,
            bow_shot_cooldown: 0.0,
            lightning_timer: 2.0,
            lightning_flash: 0.0,
            last_season: 0,
            other_world,
            portal_timer: 0.0,
            portal_cooldown: 1.5,
            render_dist: std::env::var("MCR_RD")
                .ok()
                .and_then(|v| v.parse::<i32>().ok())
                .map(|v| v.clamp(2, 12))
                .unwrap_or(start_settings.graphics_rd()),
            render_scale: std::env::var("MCR_SCALE")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
                .map(|v| v.clamp(0.4, 1.0))
                .unwrap_or(start_settings.graphics_scale()),
            prof_tex: 0.0,
            prof_enc: 0.0,
            prof_sub: 0.0,
            prof_pres: 0.0,
            prof_n: 0,
            prof_draws: 0,
            prof_indices: 0,
        };
        // make sure the area around the player has terrain immediately
        let pcx = renderer.player.pos.x.div_euclid(16.0) as i32;
        let pcz = renderer.player.pos.z.div_euclid(16.0) as i32;
        for dz in -1..=1 {
            for dx in -1..=1 {
                renderer.world.ensure_chunk(pcx + dx, pcz + dz);
            }
        }
        // restore saved mobs (MCR2); otherwise seed a few passive animals near spawn
        if !saved_mobs.is_empty() {
            log::info!("restored {} saved mobs", saved_mobs.len());
            renderer.mobs = saved_mobs.into_iter().map(|m| m.into_mob()).collect();
        }
        let seed_mix = renderer.world.seed.wrapping_mul(2654435761) ^ renderer.tick.to_bits();
        renderer.mob_rng = Rng::new(seed_mix as u64);
        if renderer.mobs.is_empty() {
            for _ in 0..3 {
                let before = renderer.mobs.len();
                mobs::try_spawn(&renderer.world, &mut renderer.mobs, renderer.player.pos, &mut renderer.mob_rng, true);
                if renderer.mobs.len() == before && renderer.mobs.len() >= 3 {
                    break;
                }
            }
        }
        // MCR_SHOWCASE=1 spawns one of each mob in front of the spawn for a visual smoke test
        if std::env::var("MCR_SHOWCASE").is_ok() {
            let p0 = renderer.player.pos;
            let (pxi, pzi) = (p0.x.floor() as i32, p0.z.floor() as i32);
            // level and clear a 15x15 glade so the line-up is always visible, even in a forest
            let mut top = 0;
            for dz in -12..=2 {
                for dx in -7..=7 {
                    top = top.max(renderer.world.column_info(pxi + dx, pzi + dz).height);
                }
            }
            for dz in -12..=2 {
                for dx in -7..=7 {
                    let (gx, gz) = (pxi + dx, pzi + dz);
                    let gh = renderer.world.column_info(gx, gz).height;
                    for y in (gh + 1)..=top {
                        renderer.world.set_block(gx, y, gz, DIRT);
                    }
                    renderer.world.set_block(gx, top, gz, GRASS);
                    for y in (top + 1)..=(top + 14).min(crate::world::WORLD_HEIGHT as i32 - 1) {
                        renderer.world.set_block(gx, y, gz, AIR);
                    }
                }
            }
            let p = Vec3::new(p0.x, top as f32 + 1.0, p0.z);
            let f = Vec3::new(0.0, 0.0, -1.0);
            let r = Vec3::new(1.0, 0.0, 0.0);
            let lift = Vec3::new(0.0, 0.05, 0.0);
            renderer.mobs.push(Mob::new(mobs::MobKind::Pig, p + f * 4.2 - r * 2.6 + lift));
            renderer.mobs.push(Mob::new(mobs::MobKind::Sheep, p + f * 5.2 - r * 1.55 + lift));
            renderer.mobs.push(Mob::new(mobs::MobKind::Cow, p + f * 5.6 - r * 0.4 + lift));
            renderer.mobs.push(Mob::new(mobs::MobKind::Creeper, p + f * 3.6 + r * 0.9 + lift));
            renderer.mobs.push(Mob::new(mobs::MobKind::Zombie, p + f * 4.9 + r * 1.9 + lift));
            renderer.mobs.push(Mob::new(mobs::MobKind::Skeleton, p + f * 5.9 + r * 2.8 + lift));
            renderer.mobs.push(Mob::new(mobs::MobKind::Spider, p + f * 3.3 + r * 2.9 + lift));
            // early morning light (below the daylight-burn threshold) and a camera flying above,
            // so the line-up stays calm long enough for a screenshot
            renderer.world.time = 0.02 * crate::world::DAY_LENGTH;
            renderer.player.pos = p + Vec3::new(0.0, 9.0, 0.0);
            renderer.player.yaw = 0.0;
            renderer.player.mode = GameMode::Creative;
            renderer.player.flying = true;
            renderer.player.pitch = -0.95;
            renderer.debug = true;
        }
        // Normal launch: loading screen -> main menu. Debug/automation env vars skip the UI.
        let auto_game = renderer.smoke_remaining.is_some()
            || std::env::var("MCR_VISIT").is_ok()
            || std::env::var("MCR_SHOWCASE").is_ok()
            || std::env::var("MCR_UI").is_ok();
        if auto_game {
            if let Ok(what) = std::env::var("MCR_VISIT") {
                renderer.visit(&what);
                renderer.debug = true;
            }
            renderer.loading = None;
            renderer.in_menu = false;
            renderer.capture_cursor_inner();
            // MCR_UI=<inventory|table|creative|furnace|items> opens a screen with test items (visual checks)
            if let Ok(ui) = std::env::var("MCR_UI") {
                renderer.debug = true;
                let test_items = [
                    ItemStack::new(OAK_LOG as u16, 12),
                    ItemStack::new(OAK_PLANKS as u16, 24),
                    ItemStack::new(items::ITEM_STICK, 16),
                    ItemStack::new(COBBLE as u16, 32),
                    ItemStack::new(items::ITEM_IRON_INGOT, 4),
                    ItemStack::new(items::ITEM_DIAMOND, 2),
                    ItemStack::new(items::ITEM_COAL, 8),
                    ItemStack::new(items::ITEM_RAW_IRON, 3),
                    ItemStack::new(items::tool_item(1, ToolKind::Pickaxe), 1),
                    ItemStack::new(items::FOOD_ITEM_BASE + 1, 5),
                ];
                for st in test_items {
                    renderer.player.inv.add(st);
                }
                match ui.as_str() {
                    "skin" => {
                        renderer.release_cursor();
                        renderer.in_menu = true;
                        renderer.in_skin_editor = true;
                    }
                    "menu" => {
                        renderer.release_cursor();
                        renderer.in_menu = true;
                    }
                    "inventory" => {
                        renderer.open_inventory(InvUi::Survival { table: false });
                        for i in 0..4 {
                            renderer.craft_grid[i] = Some(ItemStack::new(OAK_PLANKS as u16, 1));
                        }
                    }
                    "table" => {
                        renderer.open_inventory(InvUi::Survival { table: true });
                        // wooden pickaxe pattern: planks on top, sticks down the middle
                        for x in 0..3 {
                            renderer.craft_grid[x] = Some(ItemStack::new(OAK_PLANKS as u16, 1));
                        }
                        renderer.craft_grid[4] = Some(ItemStack::new(items::ITEM_STICK, 1));
                        renderer.craft_grid[7] = Some(ItemStack::new(items::ITEM_STICK, 1));
                    }
                    "creative" => {
                        renderer.toggle_mode();
                        renderer.open_inventory(InvUi::Creative);
                    }
                    "furnace_live" => {
                        // places a furnace in front and leaves the player in the game (for interaction tests)
                        let p = renderer.player.pos;
                        let f = renderer.player.forward();
                        let hdir = Vec3::new(f.x, 0.0, f.z).normalize_or_zero();
                        let tx = (p.x + hdir.x * 2.2).floor() as i32;
                        let tz = (p.z + hdir.z * 2.2).floor() as i32;
                        let ty = (p.y + 0.5).floor() as i32; // feet-level air cell, furnace sits on the ground
                        for dy in 0..3 {
                            renderer.world.set_block(tx, ty + dy, tz, AIR);
                        }
                        renderer.world.set_block(tx, ty, tz, FURNACE);
                        renderer.world.notify_fluid(tx, ty, tz);
                        let eye_y = p.y + crate::player::EYE_HEIGHT;
                        renderer.player.pitch = ((ty as f32 + 0.5 - eye_y) / 2.2).atan();
                        renderer.player.selected = 7; // raw iron
                    }
                    "furnace" => {
                        let p = renderer.player.pos;
                        let f = renderer.player.forward();
                        let hdir = Vec3::new(f.x, 0.0, f.z).normalize_or_zero();
                        let tx = (p.x + hdir.x * 2.2).floor() as i32;
                        let tz = (p.z + hdir.z * 2.2).floor() as i32;
                        let ty = (p.y - 0.05).floor() as i32;
                        renderer.world.set_block(tx, ty, tz, FURNACE);
                        renderer.open_inventory(InvUi::Furnace((tx, ty, tz)));
                        if let Some(fs) = renderer.world.furnaces.get_mut(&(tx, ty, tz)) {
                            fs.input = Some(ItemStack::new(items::ITEM_RAW_IRON, 3));
                            fs.fuel = Some(ItemStack::new(items::ITEM_COAL, 2));
                            fs.burn_time = 60.0;
                            fs.burn_total = 80.0;
                            fs.cook_progress = 4.0;
                        }
                    }
                    "chest" => {
                        // place a chest in front and open it: its rolled village loot is shown in the UI
                        let p = renderer.player.pos;
                        let f = renderer.player.forward();
                        let hdir = Vec3::new(f.x, 0.0, f.z).normalize_or_zero();
                        let tx = (p.x + hdir.x * 2.2).floor() as i32;
                        let tz = (p.z + hdir.z * 2.2).floor() as i32;
                        let ty = (p.y - 0.05).floor() as i32;
                        renderer.world.set_block(tx, ty, tz, CHEST);
                        renderer.open_inventory(InvUi::Chest((tx, ty, tz)));
                    }
                    "pond" => {
                        // flat 9x9 pond of water sources in a cleared glade + an elevated look-down camera
                        let px = renderer.player.pos.x.floor() as i32;
                        let pz = renderer.player.pos.z.floor() as i32;
                        let mut top = 0;
                        for dz in -4..=4 {
                            for dx in -4..=4 {
                                top = top.max(renderer.world.column_info(px + dx, pz + dz).height);
                            }
                        }
                        let wy = top + 1;
                        for dz in -12..=12 {
                            for dx in -12..=12 {
                                let h = renderer.world.column_info(px + dx, pz + dz).height;
                                // clear plants and trees above the water line
                                for y in (wy + 2)..(wy + 16).min(crate::world::WORLD_HEIGHT as i32 - 1) {
                                    renderer.world.set_block(px + dx, y, pz + dz, AIR);
                                }
                                if dx.abs() <= 4 && dz.abs() <= 4 {
                                    for y in (h + 1)..=(wy + 1) {
                                        renderer.world.set_block(px + dx, y, pz + dz, AIR);
                                    }
                                    // stack sources from the terrain up to a single flat surface at wy + 1
                                    for y in (h + 1)..=wy {
                                        renderer.world.set_block(px + dx, y, pz + dz, WATER);
                                    }
                                }
                            }
                        }
                        renderer.player.pos = Vec3::new(px as f32 + 0.5, wy as f32 + 7.0, pz as f32 + 10.5);
                        renderer.player.mode = GameMode::Creative;
                        renderer.player.flying = true;
                        renderer.player.yaw = 0.0;
                        renderer.player.pitch = -0.62;
                        renderer.update_chunks(0.05);
                    }
                    "items" => {
                        let p = renderer.player.pos;
                        let f = renderer.player.forward();
                        let drops = [
                            (OAK_LOG as u16, 2),
                            (items::ITEM_DIAMOND, 1),
                            (items::ITEM_RAW_IRON, 3),
                            (items::tool_item(3, ToolKind::Pickaxe), 1),
                            (items::FOOD_ITEM_BASE + 1, 4),
                            (BRICKS as u16, 16),
                        ];
                        for (i, (id, count)) in drops.into_iter().enumerate() {
                            let off = (i as f32 - 2.5) * 0.55;
                            let pos = p + f * 2.6 + Vec3::new(off, 0.8, off * 0.4);
                            renderer.spawn_item_entity(pos, ItemStack::new(id, count), Vec3::ZERO);
                            if let Some(e) = renderer.item_entities.last_mut() {
                                e.on_ground = true;
                                e.pickup_delay = 999.0;
                            }
                        }
                    }
                    _ => {}
                }
            }
        } else {
            renderer.release_cursor();
            renderer.in_menu = false;
            renderer.loading = Some(LoadingState { timer: 0.0, to_game: false });
        }
        Ok(renderer)
    }

    /// Create a fresh world's player at a dry, open spawn column in chunk (0, 0).
    fn fresh_player(world: &mut World) -> Player {
        world.ensure_chunk(0, 0);
        let mut best = (8.5f32, 80.0f32, 8.5f32);
        'outer: for lz in 0..16 {
            for lx in 0..16 {
                let col = world.column_info(lx, lz);
                if col.height > crate::world::SEA_LEVEL + 1 && col.height < 110 {
                    let h = world.highest_solid(lx, lz).unwrap_or(col.height);
                    // prefer a column with open air above (not inside a tree canopy)
                    if world.get_block(lx, h + 1, lz) == AIR && world.get_block(lx, h + 2, lz) == AIR && world.get_block(lx + 1, h + 1, lz) == AIR {
                        best = (lx as f32 + 0.5, h as f32 + 1.05, lz as f32 + 0.5);
                        break 'outer;
                    }
                }
            }
        }
        world.spawn = Vec3::new(best.0, best.1, best.2);
        let mut p = Player::new(world.spawn);
        if let Some(h) = world.highest_solid(best.0 as i32, best.2 as i32) {
            p.pos.y = h as f32 + 1.02;
            p.spawn = p.pos;
        }
        p
    }

    // ---------------- menus & world lifecycle ----------------

    fn enter_play(&mut self) {
        self.loading = None;
        self.in_menu = false;
        self.inventory_open = false;
        self.dead = false;
        self.death_timer = 0.0;
        self.fade = 1.0;
        self.prev_health = self.player.health;
        self.foot_accum = 0.0;
        self.swim_accum = 0.0;
        self.capture_cursor_inner();
    }

    fn start_new_world(&mut self) {
        // prefer the first empty slot; if every slot is taken, overwrite the current one
        let mut target = self.current_slot;
        for sl in 0..crate::world::SAVE_SLOTS {
            if crate::world::peek_save(&crate::world::slot_path(sl)).is_none() {
                target = sl;
                break;
            }
        }
        self.start_new_world_in(target);
    }

    /// Reset the renderer into a freshly generated world stored under `slot` (stays in memory
    /// until something saves it).
    fn fresh_world_in(&mut self, slot: usize) {
        self.current_slot = slot;
        self.world_id += 1;
        let seed = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u32).unwrap_or(777);
        let mut world = World::new(seed);
        let player = Self::fresh_player(&mut world);
        self.world = world;
        self.player = player;
        self.mobs.clear();
        self.gpu_chunks.clear();
        self.gen_inflight.clear();
        self.mesh_inflight.clear();
        self.particles.clear();
        self.villagers.clear();
        self.villager_villages.clear();
        self.villager_timer = 0.0;
        self.sensor_timer = 0.0;
        self.spike_cd = 0.0;
        self.other_world = None;
        self.portal_timer = 0.0;
        self.portal_cooldown = 1.5;
        self.breaking = None;
        self.break_progress = 0.0;
        self.inventory_open = false;
        self.inv_ui = InvUi::None;
        self.drag = None;
        self.held_stack = None;
        self.item_entities.clear();
        self.minecarts.clear();
        self.riding_cart = None;
        self.fishing = None;
        self.boats.clear();
        self.riding_boat = None;
        self.riding_horse = None;
        self.spell_projectiles.clear();
        self.spell_cooldown = 0.0;
        self.thrown.clear();
        self.grapple_line = None;
        self.grapple_cd = 0.0;
        self.parachute_timer = 0.0;
        self.caravan = None;
        self.caravan_offers.clear();
        self.wanderers.clear();
        self.wander_spawn_timer = 0.5;
        self.wander_event_cd = 180.0;
        self.dialogue_npc = None;
        self.dialogue_line.clear();
        self.npc_task = None;
        self.meteors.clear();
        self.meteor_shower_left = 0;
        self.creative_scroll = 0;
        self.anvil_item = None;
        self.chunk_scan_timer = 0.0;
        self.last_chunk = None;
        self.plate_timer = 0.0;
        self.auto_perf_cooldown = 2.0;
        self.low_fps_streak = 0;
        self.sandstorm_left = 0.0;
        self.last_season = self.world.season_index();
        self.sandstorm_cd = 80.0;
        self.ashfall_left = 0.0;
        self.ashfall_cd = 120.0;
        self.bloom_left = 0.0;
        self.bloom_cd = 140.0;
        self.bloom_tick = 0.0;
        self.frenzy_left = 0.0;
        self.frenzy_cd = 140.0;
        self.bottle_cd = 90.0;
        self.shadow_frame = true;
        self.auto_tick = 0.0;
        self.auto_crop_tick = 0.0;
        self.hail_timer = 0.0;
        self.ice_tick = 0.0;
        self.gift_cd = 200.0;
        self.trial_wave = 0;
        self.trial_timer = 0.0;
        self.trial_center = None;
        self.trial_cd = 0.0;
        self.beach_chest_cd = 120.0;
        self.festival_cd = 160.0;
        self.festival_left = 0.0;
        self.festival_burst_timer = 0.0;
        self.net = None;
        self.remote_players.clear();
        self.last_chest_pos = None;
        self.last_chest_net.clear();
        self.chest_sync_ready = false;
        self.last_quest_net = None;
        self.next_item_id = 1;
        self.chat_open = false;
        self.chat_input.clear();
        self.chat_log.clear();
        self.debug = false;
        self.toast = None;
        self.loaded_from_save = false;
        let pcx = self.player.pos.x.div_euclid(16.0) as i32;
        let pcz = self.player.pos.z.div_euclid(16.0) as i32;
        for dz in -1..=1 {
            for dx in -1..=1 {
                self.world.ensure_chunk(pcx + dx, pcz + dz);
            }
        }
        let seed_mix = self.world.seed.wrapping_mul(2654435761) ^ 12345;
        self.mob_rng = Rng::new(seed_mix as u64);
        for _ in 0..3 {
            mobs::try_spawn(&self.world, &mut self.mobs, self.player.pos, &mut self.mob_rng, true);
        }
    }

    fn start_new_world_in(&mut self, slot: usize) {
        self.fresh_world_in(slot);
        self.release_cursor();
        self.in_menu = false;
        self.in_worlds_menu = false;
        self.in_skin_editor = false;
        self.loading = Some(LoadingState { timer: 0.0, to_game: true });
        self.fade = 1.0;
    }

    fn refresh_world_slots(&mut self) {
        self.world_slots = (0..crate::world::SAVE_SLOTS)
            .map(|sl| crate::world::peek_save(&crate::world::slot_path(sl)))
            .collect();
    }

    /// Load save slot `slot` into the renderer and drop into gameplay (via the loading screen).
    fn load_slot_and_play(&mut self, slot: usize) {
        let path = crate::world::slot_path(slot);
        let Some((world, save, mobs, other)) = World::load_full(&path) else {
            self.start_new_world_in(slot);
            return;
        };
        self.reset_dimension_render_state();
        let mut p = Player::new(save.spawn);
        save.apply(&mut p);
        self.current_slot = slot;
        self.world = world;
        self.last_season = self.world.season_index();
        self.player = p;
        self.other_world = other;
        self.mobs = mobs.into_iter().map(|m| m.into_mob()).collect();
        self.loaded_from_save = true;
        self.in_worlds_menu = false;
        self.in_skin_editor = false;
        self.in_menu = false;
        self.loading = Some(LoadingState { timer: 0.0, to_game: true });
        self.fade = 1.0;
        self.debug = false;
        self.toast = None;
        self.save_timer = 0.0;
        self.portal_cooldown = 1.5;
        self.net = None;
        self.remote_players.clear();
        self.chat_log.clear();
        self.release_cursor();
        log::info!("loaded save slot {} ({}): seed {}", slot + 1, path, self.world.seed);
    }

    fn delete_slot(&mut self, slot: usize) {
        let path = crate::world::slot_path(slot);
        let _ = std::fs::remove_file(&path);
        self.worlds_delete_armed = None;
        if slot == self.current_slot {
            // keep a fresh unsaved world in the wiped slot so the menu panorama stays alive
            self.fresh_world_in(slot);
        }
        self.refresh_world_slots();
    }

    fn click_worlds_slot(&mut self, slot: UiSlot) {
        self.audio.play(Sfx::UiClick, None);
        match slot {
            UiSlot::WorldLoad(i) => self.load_slot_and_play(i),
            UiSlot::WorldNew(i) => self.start_new_world_in(i),
            UiSlot::WorldDelete(i) => {
                if self.worlds_delete_armed == Some(i) {
                    self.delete_slot(i);
                } else {
                    self.worlds_delete_armed = Some(i);
                }
            }
            UiSlot::WorldsBack => {
                self.in_worlds_menu = false;
                self.worlds_delete_armed = None;
            }
            _ => {}
        }
    }

    fn click_settings_slot(&mut self, slot: UiSlot) {
        if slot == UiSlot::SettingsBack {
            self.audio.play(Sfx::UiClick, None);
            self.in_settings_menu = false;
        } else {
            self.click_pause_slot(slot);
        }
    }

    fn click_mods_slot(&mut self, slot: UiSlot) {
        self.audio.play(Sfx::UiClick, None);
        match slot {
            UiSlot::ModToggle(i) => crate::mods::toggle(i),
            UiSlot::ModUp(i) => crate::mods::move_entry(i, -1),
            UiSlot::ModDown(i) => crate::mods::move_entry(i, 1),
            UiSlot::ModsBack => self.in_mods_menu = false,
            _ => {}
        }
    }

    fn after_graphics_change(&mut self) {
        let s = *self.audio.settings();
        self.render_dist = s.graphics_rd();
        let scale = s.graphics_scale();
        if (scale - self.render_scale).abs() > 0.001 {
            self.render_scale = scale;
            let (w, h) = self.size;
            if w > 0 && h > 0 {
                self.resize(w, h);
            }
        }
    }

    fn apply_graphics_preset(&mut self, p: u8) {
        self.audio.with_settings(|s| s.apply_preset(p));
        self.audio.save_settings();
        self.after_graphics_change();
    }

    fn click_pause_slot(&mut self, slot: UiSlot) {
        let s = *self.audio.settings();
        let msaa = s.graphics_msaa();
        let rd = s.graphics_rd();
        let prev = |x: u32| match x { 4 => 2, _ => 1 };
        let next = |x: u32| match x { 1 => 2, 2 => 4, _ => 4 };
        match slot {
            UiSlot::GraphicsMsaaDown => {
                self.audio.set_graphics(prev(msaa), rd);
                self.audio.save_settings();
                self.audio.play(Sfx::UiClick, None);
            }
            UiSlot::GraphicsMsaaUp => {
                self.audio.set_graphics(next(msaa), rd);
                self.audio.save_settings();
                self.audio.play(Sfx::UiClick, None);
            }
            UiSlot::GraphicsRdDown => {
                let nrd = (rd - 1).clamp(2, 12);
                self.audio.set_graphics(msaa, nrd);
                self.audio.save_settings();
                self.after_graphics_change();
                self.audio.play(Sfx::UiClick, None);
            }
            UiSlot::GraphicsRdUp => {
                let nrd = (rd + 1).clamp(2, 12);
                self.audio.set_graphics(msaa, nrd);
                self.audio.save_settings();
                self.after_graphics_change();
                self.audio.play(Sfx::UiClick, None);
            }
            UiSlot::GraphicsPresetDown => {
                self.audio.with_settings(|s| s.cycle_preset(-1));
                self.audio.save_settings();
                self.after_graphics_change();
                self.audio.play(Sfx::UiClick, None);
            }
            UiSlot::GraphicsPresetUp => {
                self.audio.with_settings(|s| s.cycle_preset(1));
                self.audio.save_settings();
                self.after_graphics_change();
                self.audio.play(Sfx::UiClick, None);
            }
            UiSlot::GraphicsScaleDown => {
                self.audio.with_settings(|s| { s.render_scale = (s.graphics_scale() - 0.1).clamp(0.4, 1.0); });
                self.audio.save_settings();
                self.after_graphics_change();
                self.audio.play(Sfx::UiClick, None);
            }
            UiSlot::GraphicsScaleUp => {
                self.audio.with_settings(|s| { s.render_scale = (s.graphics_scale() + 0.1).clamp(0.4, 1.0); });
                self.audio.save_settings();
                self.after_graphics_change();
                self.audio.play(Sfx::UiClick, None);
            }
            UiSlot::GraphicsShadows => {
                self.audio.with_settings(|s| { s.shadows = !s.shadows; });
                self.audio.save_settings();
                self.audio.play(Sfx::UiClick, None);
            }
            UiSlot::GraphicsParticlesDown => {
                self.audio.with_settings(|s| { s.particles = s.particles.saturating_sub(20); });
                self.audio.save_settings();
                self.audio.play(Sfx::UiClick, None);
            }
            UiSlot::GraphicsParticlesUp => {
                self.audio.with_settings(|s| { s.particles = (s.particles + 20).min(100); });
                self.audio.save_settings();
                self.audio.play(Sfx::UiClick, None);
            }
            UiSlot::GraphicsFpsDown => {
                let steps = [0u16, 30, 60, 120, 240, 1000];
                let cur = s.graphics_fps_limit();
                let i = steps.iter().position(|&v| v == cur).unwrap_or(0);
                let n = steps[i.saturating_sub(1)];
                self.audio.with_settings(|st| st.fps_limit = n);
                self.audio.save_settings();
                self.audio.play(Sfx::UiClick, None);
            }
            UiSlot::GraphicsFpsUp => {
                let steps = [0u16, 30, 60, 120, 240, 1000];
                let cur = s.graphics_fps_limit();
                let i = steps.iter().position(|&v| v == cur).unwrap_or(0);
                let n = steps[(i + 1).min(steps.len() - 1)];
                self.audio.with_settings(|st| st.fps_limit = n);
                self.audio.save_settings();
                self.audio.play(Sfx::UiClick, None);
            }
            _ => {}
        }
    }

    fn save_and_to_menu(&mut self) {
        self.save_game();
        self.net = None;
        self.remote_players.clear();
        self.chat_open = false;
        self.chat_log.clear();
        self.release_cursor();
        self.inventory_open = false;
        self.drag = None;
        self.dead = false;
        self.death_timer = 0.0;
        self.in_menu = true;
        self.in_worlds_menu = false;
        self.in_skin_editor = false;
        self.loading = None;
        self.breaking = None;
        self.break_progress = 0.0;
        self.loaded_from_save = true;
    }

    fn activate_ui(&mut self, action: UiAction) {
        self.audio.play(Sfx::UiClick, None);
        match action {
            UiAction::Play => self.enter_play(),
            UiAction::NewWorld => self.start_new_world(),
            UiAction::Quit => {
                self.save_game();
                std::process::exit(0);
            }
            UiAction::Resume => self.capture_cursor_inner(),
            UiAction::SaveToMenu => self.save_and_to_menu(),
            UiAction::OpenSkin => {
                self.in_skin_editor = true;
                self.in_settings_menu = false;
                self.preview_rect = None;
            }
            UiAction::OpenSettings => {
                self.in_settings_menu = true;
                self.in_worlds_menu = false;
                self.in_mods_menu = false;
                self.in_skin_editor = false;
            }
            UiAction::OpenWorlds => {
                self.refresh_world_slots();
                self.in_worlds_menu = true;
                self.in_mods_menu = false;
                self.worlds_delete_armed = None;
            }
            UiAction::OpenMods => {
                self.in_mods_menu = true;
                self.in_worlds_menu = false;
                self.in_skin_editor = false;
                self.in_settings_menu = false;
            }
            UiAction::OpenLan => {
                self.in_lan_menu = true;
                self.in_worlds_menu = false;
                self.in_mods_menu = false;
                self.in_enabled_menus_off();
                self.lan_error = None;
            }
            UiAction::LanJoin => self.join_lan(),
            UiAction::LanBack => {
                self.in_lan_menu = false;
                self.lan_error = None;
            }
            UiAction::ToggleLan => self.toggle_lan(),
            UiAction::DeathRespawn => self.respawn_after_death(),
            UiAction::DeathToMenu => {
                self.dead = false;
                self.death_timer = 0.0;
                self.save_and_to_menu();
            }
        }
    }

    fn in_enabled_menus_off(&mut self) {
        self.in_skin_editor = false;
        self.in_settings_menu = false;
    }

    fn net_is_client(&self) -> bool {
        matches!(self.net, Some(NetSession::Client { .. }))
    }

    fn net_is_host(&self) -> bool {
        matches!(self.net, Some(NetSession::Host { .. }))
    }

    fn add_chat(&mut self, text: String) {
        self.chat_log.push((text, 9.0));
        if self.chat_log.len() > 8 {
            let excess = self.chat_log.len() - 8;
            self.chat_log.drain(0..excess);
        }
    }

    fn broadcast_net(&mut self, msg: &crate::net::ServerMsg) {
        if let Some(NetSession::Host { host }) = self.net.as_mut() {
            host.broadcast(msg);
        }
    }

    fn broadcast_net_chest(&mut self, pos: (i32, i32, i32), slots: Vec<Option<crate::net::NetStack>>) {
        if let Some(NetSession::Host { host }) = self.net.as_mut() {
            host.broadcast(&crate::net::ServerMsg::Chest { x: pos.0, y: pos.1, z: pos.2, slots });
        }
    }

    fn net_block_changed(&mut self, x: i32, y: i32, z: i32, id: u8) {
        match self.net.as_mut() {
            Some(NetSession::Host { host }) => host.broadcast(&crate::net::ServerMsg::Block { x, y, z, id }),
            Some(NetSession::Client { client, .. }) => client.send(&crate::net::ClientMsg::Block { x, y, z, id }),
            None => {}
        }
    }

    fn send_chat(&mut self, text: String) {
        let t = text.trim().to_string();
        if t.is_empty() {
            return;
        }
        if self.net_is_host() {
            let name = crate::net::local_name();
            self.add_chat(format!("{}: {}", name, t));
            let msg = crate::net::ServerMsg::Chat { from: name, text: t };
            self.broadcast_net(&msg);
        } else if self.net_is_client() {
            if let Some(NetSession::Client { client, .. }) = self.net.as_mut() {
                client.send(&crate::net::ClientMsg::Chat { text: t });
            }
        } else {
            self.add_chat(format!("(local) {}", t));
        }
    }

    fn update_net(&mut self, dt: f32) {
        for c in self.chat_log.iter_mut() {
            c.1 -= dt;
        }
        self.chat_log.retain(|c| c.1 > 0.0);
        self.net_tick += dt;
        self.mob_sync_tick += dt;
        let host_events = match self.net.as_mut() {
            Some(NetSession::Host { host }) => host.poll(),
            _ => Vec::new(),
        };
        for ev in host_events {
            match ev {
                crate::net::HostEvent::Join { id, name } => {
                    let edits = self.world_edit_snapshot();
                    let players = self.net_players_local();
                    let achievements: Vec<String> = crate::achievements::LIST
                        .iter()
                        .filter(|a| self.world.has_achievement(a.key))
                        .map(|a| a.key.to_string())
                        .collect();
                    let welcome = crate::net::ServerMsg::Welcome {
                        id,
                        seed: self.world.seed,
                        time: self.world.time,
                        dimension: self.world.dimension.index(),
                        spawn: [self.player.spawn.x, self.player.spawn.y, self.player.spawn.z],
                        edits,
                        players,
                        achievements,
                    };
                    let quests = crate::net::ServerMsg::Quests {
                        completed: self.world.quests_completed,
                        active: self.world.active_quest.as_ref().map(quest_to_net),
                    };
                    let joined = crate::net::ServerMsg::Joined { id, name: name.clone() };
                    if let Some(NetSession::Host { host }) = self.net.as_mut() {
                        host.send(id, &welcome);
                        host.send(id, &quests);
                        host.broadcast_except(id, &joined);
                    }
                    self.add_chat(format!("{} joined the game", name));
                    self.toast = Some((format!("{} JOINED LAN", name), 1.8));
                }
                crate::net::HostEvent::Block { id, x, y, z, bid } => {
                    let old = self.world.get_block(x, y, z);
                    self.world.add_edit(x, y, z, bid);
                    if is_crop(bid) {
                        // client-planted crops register with the host's growth scheduler
                        if crate::block::crop_stage(bid) < 2 {
                            self.world.crop_growth.entry((x, y, z)).or_insert(0.0);
                        }
                    } else {
                        self.world.crop_growth.remove(&(x, y, z));
                    }
                    if bid == CHEST || bid == BARREL {
                        // player-placed containers start empty for everyone
                        self.world.chests.insert((x, y, z), items::ChestState::default());
                    } else if bid == AIR && matches!(old, CHEST | BARREL) {
                        // remote player broke a container: host drops its contents as shared items
                        let state = self.world.chests.remove(&(x, y, z))
                            .unwrap_or_else(|| self.generated_chest_loot_at((x, y, z)));
                        let c = Vec3::new(x as f32 + 0.5, y as f32 + 0.6, z as f32 + 0.5);
                        for st in state.slots.into_iter().flatten() {
                            self.scatter_item(c, st);
                        }
                    }
                    let msg = crate::net::ServerMsg::Block { x, y, z, id: bid };
                    if let Some(NetSession::Host { host }) = self.net.as_mut() {
                        host.broadcast_except(id, &msg);
                    }
                }
                crate::net::HostEvent::Chat { id, text } => {
                    let from = match self.net.as_ref() {
                        Some(NetSession::Host { host }) => host.player_name(id),
                        _ => "?".to_string(),
                    };
                    self.add_chat(format!("{}: {}", from, text));
                    let msg = crate::net::ServerMsg::Chat { from, text };
                    self.broadcast_net(&msg);
                }
                crate::net::HostEvent::HitMob { idx, dmg } => {
                    if let Some(m) = self.mobs.get_mut(idx as usize) {
                        if m.health > 0.0 {
                            m.health -= dmg;
                            m.hurt_timer = 0.35;
                        }
                    }
                }
                crate::net::HostEvent::HitPlayer { id, target, dmg } => {
                    let mut apply_self: Option<String> = None;
                    let mut send_to: Option<(u32, crate::net::ServerMsg)> = None;
                    if let Some(NetSession::Host { host }) = self.net.as_ref() {
                        let from = host.player_name(id);
                        let apos = host.player_pos(id);
                        let tpos = if target == 0 {
                            Some((self.player.pos.x, self.player.pos.y, self.player.pos.z))
                        } else {
                            host.player_pos(target)
                        };
                        if let (Some(a), Some(b)) = (apos, tpos) {
                            let dx = a.0 - b.0;
                            let dy = a.1 - b.1;
                            let dz = a.2 - b.2;
                            if target == 0 || dx * dx + dy * dy + dz * dz <= 100.0 {
                                if target == 0 {
                                    apply_self = Some(from);
                                } else {
                                    send_to = Some((target, crate::net::ServerMsg::Damage { from, dmg }));
                                }
                            }
                        }
                    }
                    if let Some(from) = apply_self {
                        if self.player.mode != GameMode::Creative {
                            self.player.damage(dmg);
                        }
                        self.audio.play(Sfx::PlayerHurt, None);
                        self.toast = Some((format!("HIT BY {}", from), 1.8));
                    }
                    if let Some((tid, msg)) = send_to {
                        if let Some(NetSession::Host { host }) = self.net.as_mut() {
                            host.send(tid, &msg);
                        }
                    }
                }
                crate::net::HostEvent::ChestGet { id, x, y, z } => {
                    let pos = (x, y, z);
                    if !self.world.chests.contains_key(&pos) {
                        let loot = self.generated_chest_loot_at(pos);
                        self.world.chests.insert(pos, loot);
                    }
                    let slots = chest_to_net(&self.world.chests[&pos]);
                    let msg = crate::net::ServerMsg::Chest { x, y, z, slots };
                    if let Some(NetSession::Host { host }) = self.net.as_mut() {
                        host.send(id, &msg);
                    }
                }
                crate::net::HostEvent::ChestSet { id, x, y, z, slots } => {
                    let cpos = {
                        let cp = match self.net.as_ref() {
                            Some(NetSession::Host { host }) => host.player_pos(id),
                            _ => None,
                        };
                        cp.map_or(false, |(px, py, pz)| {
                            let dx = px - x as f32;
                            let dy = py - y as f32;
                            let dz = pz - z as f32;
                            dx * dx + dy * dy + dz * dz <= 144.0
                        })
                    };
                    if cpos && matches!(self.world.get_block(x, y, z), CHEST | BARREL) {
                        let chest = apply_net_chest(&slots);
                        let net = chest_to_net(&chest);
                        self.world.chests.insert((x, y, z), chest);
                        self.broadcast_net(&crate::net::ServerMsg::Chest { x, y, z, slots: net });
                    }
                }
                crate::net::HostEvent::ItemSpawnReq { id, item, x, y, z, vx, vy, vz } => {
                    let near = match self.net.as_ref() {
                        Some(NetSession::Host { host }) => host.player_pos(id).map_or(false, |(px, py, pz)| {
                            let dx = px - x;
                            let dy = py - y;
                            let dz = pz - z;
                            dx * dx + dy * dy + dz * dz <= 256.0
                        }),
                        _ => false,
                    };
                    if near {
                        if let Some(st) = from_net_stack(item) {
                            self.spawn_item_entity(Vec3::new(x, y, z), st, Vec3::new(vx, vy, vz));
                        }
                    }
                }
                crate::net::HostEvent::ItemPickup { id, item_id } => {
                    let cpos = match self.net.as_ref() {
                        Some(NetSession::Host { host }) => host.player_pos(id),
                        _ => None,
                    };
                    let found = self.item_entities.iter().position(|e| e.net_id == item_id && e.net_id != 0);
                    if let (Some(i), Some(cp)) = (found, cpos) {
                        let e = &self.item_entities[i];
                        let dx = cp.0 - e.pos.x;
                        let dy = cp.1 - e.pos.y;
                        let dz = cp.2 - e.pos.z;
                        let near = dx * dx + dy * dy + dz * dz <= 36.0;
                        let stack = e.item;
                        let nid = e.net_id;
                        if near {
                            self.item_entities.remove(i);
                            self.broadcast_net(&crate::net::ServerMsg::ItemRemove { id: nid });
                            if let Some(NetSession::Host { host }) = self.net.as_mut() {
                                host.send(id, &crate::net::ServerMsg::GiveItem { item: to_net_stack(stack) });
                            }
                        }
                    }
                }
                crate::net::HostEvent::Achieve { id, key } => {
                    if crate::achievements::index_of(&key).is_some() && self.world.unlock_achievement(&key) {
                        let by = match self.net.as_ref() {
                            Some(NetSession::Host { host }) => host.player_name(id),
                            _ => "?".to_string(),
                        };
                        self.broadcast_net(&crate::net::ServerMsg::Achievement { key, by });
                    }
                }
                crate::net::HostEvent::Quests { id: _, completed, active } => {
                    self.world.quests_completed = completed.max(self.world.quests_completed).min(1_000_000);
                    self.world.active_quest = active.as_ref().map(quest_from_net);
                }
                crate::net::HostEvent::Left { id, name } => {
                    self.remote_players.retain(|p| p.id != id);
                    let msg = crate::net::ServerMsg::Left { id };
                    self.broadcast_net(&msg);
                    self.add_chat(format!("{} left the game", name));
                }
            }
        }
        if self.net_is_host() && self.net_tick >= 0.08 && self.loading.is_none() && self.playing {
            self.net_tick = 0.0;
            let local = crate::net::NetPlayer {
                id: 0,
                name: crate::net::local_name(),
                x: self.player.pos.x,
                y: self.player.pos.y,
                z: self.player.pos.z,
                yaw: self.player.yaw,
                pitch: self.player.pitch,
                health: self.player.health,
            };
            let mut list = vec![local];
            if let Some(NetSession::Host { host }) = self.net.as_ref() {
                list.extend(host.players());
            }
            let msg = crate::net::ServerMsg::Players { time: self.world.time, dimension: self.world.dimension.index(), players: list };
            self.broadcast_net(&msg);
            let remote = match self.net.as_ref() {
                Some(NetSession::Host { host }) => host.players(),
                _ => Vec::new(),
            };
            self.remote_players = remote;
            if self.mob_sync_tick >= 0.12 {
                self.mob_sync_tick = 0.0;
                let mobs_list: Vec<crate::net::NetMob> = self
                    .mobs
                    .iter()
                    .filter(|m| m.health > 0.0)
                    .take(64)
                    .map(|m| crate::net::NetMob { kind: m.kind.index(), x: m.pos.x, y: m.pos.y, z: m.pos.z, yaw: m.yaw, health: m.health })
                    .collect();
                let msg = crate::net::ServerMsg::Mobs { list: mobs_list };
                self.broadcast_net(&msg);
            }
        }
        let client_events = match self.net.as_mut() {
            Some(NetSession::Client { client, .. }) => client.poll(),
            _ => Vec::new(),
        };
        for ev in client_events {
            match ev {
                crate::net::ClientEvent::Disconnected => {
                    self.net = None;
                    self.remote_players.clear();
                    self.last_chest_pos = None;
                    self.last_chest_net.clear();
                    self.chest_sync_ready = false;
                    self.last_quest_net = None;
                    self.chat_open = false;
                    self.toast = Some(("DISCONNECTED FROM LAN".into(), 2.5));
                    self.add_chat("Disconnected from LAN host".into());
                    break;
                }
                crate::net::ClientEvent::Msg(msg) => self.handle_server_msg(msg),
            }
        }
        if self.net_is_client() && self.net_tick >= 0.08 && self.loading.is_none() && self.playing {
            self.net_tick = 0.0;
            let msg = crate::net::ClientMsg::Move {
                x: self.player.pos.x,
                y: self.player.pos.y,
                z: self.player.pos.z,
                yaw: self.player.yaw,
                pitch: self.player.pitch,
                hp: self.player.health,
            };
            if let Some(NetSession::Client { client, .. }) = self.net.as_mut() {
                client.send(&msg);
            }
        }
        // shared quest state: host broadcasts changes, client proposes its changes to the host
        if self.loading.is_none() && !self.in_menu {
            let cur = (self.world.quests_completed, self.world.active_quest.as_ref().map(quest_to_net));
            if self.last_quest_net.as_ref() != Some(&cur) {
                self.last_quest_net = Some(cur.clone());
                if self.net_is_host() {
                    self.broadcast_net(&crate::net::ServerMsg::Quests { completed: cur.0, active: cur.1 });
                } else if self.net_is_client() {
                    if let Some(NetSession::Client { client, .. }) = self.net.as_mut() {
                        client.send(&crate::net::ClientMsg::Quests { completed: cur.0, active: cur.1 });
                    }
                }
            }
            self.update_chest_sync();
        }
    }

    /// Keep an open chest in sync across the LAN: host broadcasts its changes, the client sends
    /// its edits (after receiving the host's authoritative contents) as a full 27-slot snapshot.
    fn update_chest_sync(&mut self) {
        let InvUi::Chest(pos) = self.inv_ui else {
            self.last_chest_pos = None;
            self.last_chest_net.clear();
            return;
        };
        if !self.inventory_open || self.loading.is_some() || self.net.is_none() {
            return;
        }
        if self.net_is_client() && !self.chest_sync_ready {
            return;
        }
        let slots = match self.world.chests.get(&pos) {
            Some(c) => chest_to_net(c),
            None => vec![None; items::CHEST_SIZE],
        };
        if self.last_chest_pos == Some(pos) && self.last_chest_net == slots {
            return;
        }
        self.last_chest_pos = Some(pos);
        self.last_chest_net = slots.clone();
        match self.net.as_mut() {
            Some(NetSession::Host { host }) => {
                host.broadcast(&crate::net::ServerMsg::Chest { x: pos.0, y: pos.1, z: pos.2, slots });
            }
            Some(NetSession::Client { client, .. }) => {
                client.send(&crate::net::ClientMsg::ChestSet { x: pos.0, y: pos.1, z: pos.2, slots });
            }
            None => {}
        }
    }

    fn world_edit_snapshot(&self) -> Vec<(i32, i32, i32, u8)> {
        let mut out = Vec::new();
        for (&(cx, cz), map) in &self.world.edits {
            for (&idx, &bid) in map {
                let lx = (idx as usize) % 16;
                let lz = ((idx as usize) / 16) % 16;
                let y = (idx as usize) / 256;
                out.push((cx * 16 + lx as i32, y as i32, cz * 16 + lz as i32, bid));
            }
        }
        out
    }

    fn net_players_local(&self) -> Vec<crate::net::NetPlayer> {
        let mut v = vec![crate::net::NetPlayer {
            id: 0,
            name: crate::net::local_name(),
            x: self.player.pos.x,
            y: self.player.pos.y,
            z: self.player.pos.z,
            yaw: self.player.yaw,
            pitch: self.player.pitch,
            health: self.player.health,
        }];
        if let Some(NetSession::Host { host }) = self.net.as_ref() {
            v.extend(host.players());
        }
        v
    }

    fn handle_server_msg(&mut self, msg: crate::net::ServerMsg) {
        match msg {
            crate::net::ServerMsg::Welcome { .. } => {}
            crate::net::ServerMsg::Joined { name, .. } => {
                self.add_chat(format!("{} joined the game", name));
            }
            crate::net::ServerMsg::Left { id } => {
                self.remote_players.retain(|p| p.id != id);
            }
            crate::net::ServerMsg::Players { time, dimension: _, players } => {
                self.world.time = time;
                let my_id = match self.net.as_ref() {
                    Some(NetSession::Client { id, .. }) => *id,
                    _ => 0,
                };
                self.remote_players = players.into_iter().filter(|p| p.id != my_id).collect();
            }
            crate::net::ServerMsg::Block { x, y, z, id } => {
                self.world.add_edit(x, y, z, id);
            }
            crate::net::ServerMsg::Chat { from, text } => {
                self.add_chat(format!("{}: {}", from, text));
            }
            crate::net::ServerMsg::Chest { x, y, z, slots } => {
                let pos = (x, y, z);
                let chest = apply_net_chest(&slots);
                let net = chest_to_net(&chest);
                self.world.chests.insert(pos, chest);
                if matches!(self.inv_ui, InvUi::Chest(p) if p == pos) {
                    self.chest_sync_ready = true;
                    self.last_chest_pos = Some(pos);
                    self.last_chest_net = net;
                }
            }
            crate::net::ServerMsg::Damage { from, dmg } => {
                if self.player.mode != GameMode::Creative {
                    self.player.damage(dmg);
                }
                self.audio.play(Sfx::PlayerHurt, None);
                self.toast = Some((format!("HIT BY {}", from), 1.8));
            }
            crate::net::ServerMsg::GiveItem { item } => {
                if let Some(st) = from_net_stack(item) {
                    self.give_or_drop(st);
                    self.audio.play(Sfx::Pickup, None);
                }
            }
            crate::net::ServerMsg::ItemSpawn { id, item, x, y, z, vx, vy, vz } => {
                if id != 0 {
                    if let Some(st) = from_net_stack(item) {
                        self.item_entities.push(ItemEntity {
                            pos: Vec3::new(x, y, z),
                            vel: Vec3::new(vx, vy, vz),
                            item: st,
                            age: 0.0,
                            pickup_delay: 0.35,
                            on_ground: false,
                            net_id: id,
                        });
                    }
                }
            }
            crate::net::ServerMsg::ItemRemove { id } => {
                self.item_entities.retain(|e| e.net_id != id);
            }
            crate::net::ServerMsg::Achievement { key, by } => {
                if let Some(def) = crate::achievements::def(&key) {
                    if self.world.unlock_achievement(&key) {
                        let me = crate::net::local_name();
                        if by != me {
                            self.add_chat(format!("{} unlocked {}", by, def.name));
                            self.toast = Some((format!("{}: {}", by, def.name), 2.6));
                        }
                        self.audio.play(Sfx::Craft, None);
                    }
                }
            }
            crate::net::ServerMsg::Quests { completed, active } => {
                self.world.quests_completed = completed.min(1_000_000);
                self.world.active_quest = active.as_ref().map(quest_from_net);
                self.last_quest_net = Some((self.world.quests_completed, active));
            }
            crate::net::ServerMsg::Mobs { list } => {
                let mut new_mobs = Vec::with_capacity(list.len());
                for nm in list {
                    if let Some(kind) = mobs::MobKind::from_index(nm.kind) {
                        let mut m = mobs::Mob::new(kind, Vec3::new(nm.x, nm.y, nm.z));
                        m.yaw = nm.yaw;
                        m.health = nm.health;
                        new_mobs.push(m);
                    }
                }
                self.mobs = new_mobs;
            }
        }
    }

    fn toggle_lan(&mut self) {
        if self.net_is_host() {
            self.net = None;
            self.remote_players.clear();
            self.toast = Some(("LAN CLOSED".into(), 1.6));
            self.add_chat("LAN host closed".into());
            return;
        }
        if self.net.is_some() {
            self.toast = Some(("DISCONNECT FROM HOST FIRST".into(), 1.8));
            return;
        }
        match crate::net::Host::start(crate::net::DEFAULT_PORT) {
            Ok(host) => {
                let msg = format!("LAN OPEN: {}:{}", host.ip, host.port);
                self.toast = Some((msg.clone(), 3.5));
                self.add_chat(msg);
                self.net = Some(NetSession::Host { host });
                self.net_tick = 0.0;
                self.mob_sync_tick = 0.0;
                self.audio.play(Sfx::UiOpen, None);
            }
            Err(e) => {
                self.toast = Some((format!("LAN FAILED: {}", e), 2.5));
                self.audio.play(Sfx::CraftFail, None);
            }
        }
    }

    fn join_lan(&mut self) {
        let addr = self.lan_addr.trim().to_string();
        if addr.is_empty() {
            self.lan_error = Some("ENTER HOST ADDRESS".into());
            return;
        }
        let name = crate::net::local_name();
        let mut client = match crate::net::Client::connect(&addr, &name) {
            Ok(c) => c,
            Err(e) => {
                self.lan_error = Some(format!("CONNECT FAILED: {}", e));
                self.audio.play(Sfx::CraftFail, None);
                return;
            }
        };
        let welcome = match client.wait_welcome(std::time::Duration::from_secs(4)) {
            Ok(w) => w,
            Err(e) => {
                self.lan_error = Some(format!("NO ANSWER: {}", e));
                self.audio.play(Sfx::CraftFail, None);
                return;
            }
        };
        let crate::net::ServerMsg::Welcome { id, seed, time, dimension, spawn, edits, players, achievements } = welcome else { return };
        self.fresh_world_in(self.current_slot);
        let dim = Dimension::from_index(dimension);
        let mut world = World::new_with_dimension(seed, dim);
        world.seed = seed;
        world.time = time;
        for key in &achievements {
            world.unlock_achievement(key);
        }
        for (x, y, z, bid) in edits {
            world.add_edit(x, y, z, bid);
        }
        let pos = Vec3::new(spawn[0], spawn[1], spawn[2]);
        world.spawn = pos;
        self.world = world;
        self.last_season = self.world.season_index();
        self.player = Player::new(pos);
        self.player.pos = pos;
        self.player.spawn = pos;
        self.remote_players = players.into_iter().filter(|p| p.id != id).collect();
        self.mobs.clear();
        self.villagers.clear();
        self.villager_villages.clear();
        self.villager_timer = 0.0;
        self.sensor_timer = 0.0;
        self.spike_cd = 0.0;
        self.in_lan_menu = false;
        self.lan_error = None;
        self.in_menu = false;
        self.release_cursor();
        self.loading = Some(LoadingState { timer: 0.0, to_game: true });
        self.fade = 1.0;
        self.net = Some(NetSession::Client { client, id });
        self.net_tick = 0.0;
        self.last_chest_pos = None;
        self.last_chest_net.clear();
        self.chest_sync_ready = false;
        self.last_quest_net = Some((self.world.quests_completed, self.world.active_quest.as_ref().map(quest_to_net)));
        self.add_chat(format!("Joined LAN game as {}", name));
        log::info!("joined LAN {} as {} (seed {})", addr, name, seed);
    }

    pub fn on_text(&mut self, text: &str) {
        if self.in_menu && self.in_lan_menu {
            for c in text.chars() {
                if !c.is_control() && self.lan_addr.len() < 40 {
                    self.lan_addr.push(c);
                }
            }
        } else if self.chat_open {
            for c in text.chars() {
                if !c.is_control() && self.chat_input.len() < 140 {
                    self.chat_input.push(c);
                }
            }
        }
    }

    fn apply_skin(&mut self) {
        atlas::paint_player_tiles(&mut self.atlas_data, &self.skin);
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.atlas_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &self.atlas_data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some((atlas::SIZE * 4) as u32),
                rows_per_image: Some(atlas::SIZE as u32),
            },
            wgpu::Extent3d { width: atlas::SIZE as u32, height: atlas::SIZE as u32, depth_or_array_layers: 1 },
        );
        save_skin(&self.skin);
    }

    fn click_editor_slot(&mut self, slot: UiSlot) {
        self.audio.play(Sfx::UiClick, None);
        match slot {
            UiSlot::SkinColor(row, idx) => {
                let pal = atlas::skin_palette(row as usize);
                let Some(&c) = pal.get(idx as usize) else { return };
                match row {
                    0 => self.skin.skin = c,
                    1 => self.skin.hair = c,
                    2 => self.skin.shirt = c,
                    3 => self.skin.pants = c,
                    _ => self.skin.shoes = c,
                }
                self.apply_skin();
            }
            UiSlot::SkinDone => self.in_skin_editor = false,
            _ => {}
        }
    }

    // ---------------- inventory, modes, items ----------------

    /// Loot table of a generated chest depends on where it stands: ocean -> sunken-ship /
    /// treasure, jungle surface -> temple treasure, forest/taiga surface -> outpost cache,
    /// deep underground -> dungeon/mineshaft loot, everything else -> village pantry.
    fn generated_chest_loot_at(&self, pos: (i32, i32, i32)) -> items::ChestState {
        use crate::world::Biome::*;
        let seed = self.world.seed;
        // dungeon-specific loot tables (guaranteed boss-summon item)
        if self.world.crypt_contains(pos.0, pos.2) {
            return items::crypt_chest_loot(seed, pos.0, pos.1, pos.2);
        }
        if self.world.arena_contains(pos.0, pos.2) {
            return items::arena_chest_loot(seed, pos.0, pos.1, pos.2);
        }
        if self.world.forge_contains(pos.0, pos.2) {
            return items::forge_chest_loot(seed, pos.0, pos.1, pos.2);
        }
        if self.world.camp_contains(pos.0, pos.2) {
            return items::nomad_chest_loot(seed, pos.0, pos.1, pos.2);
        }
        if self.world.ruins_contains(pos.0, pos.2) {
            return items::ruins_chest_loot(seed, pos.0, pos.1, pos.2);
        }
        if self.world.vault_contains(pos.0, pos.2) {
            return items::crystal_vault_loot(seed, pos.0, pos.1, pos.2);
        }
        if self.world.deep_forge_contains(pos.0, pos.2) {
            return items::deep_forge_loot(seed, pos.0, pos.1, pos.2);
        }
        let biome = self.world.column_info(pos.0, pos.2).biome;
        match biome {
            Ocean | Beach | Glacier | CrystalFields if pos.1 >= 48 => items::treasure_chest_loot(seed, pos.0, pos.1, pos.2),
            Jungle if pos.1 >= 48 => items::treasure_chest_loot(seed, pos.0, pos.1, pos.2),
            Forest | Taiga if pos.1 >= 48 => items::underground_chest_loot(seed, pos.0, pos.1, pos.2),
            _ if pos.1 < 48 => items::underground_chest_loot(seed, pos.0, pos.1, pos.2),
            _ => items::village_chest_loot(seed, pos.0, pos.1, pos.2),
        }
    }

    fn open_inventory(&mut self, ui: InvUi) {
        if let InvUi::Furnace(pos) = ui {
            self.world.furnaces.entry(pos).or_default();
        }
        if let InvUi::Chest(pos) = ui {
            self.last_chest_pos = None;
            self.last_chest_net.clear();
            if self.world.vault_contains(pos.0, pos.2) || self.world.deep_forge_contains(pos.0, pos.2) {
                self.ach("delver");
            }
            if self.net_is_client() {
                // ask the host for the authoritative chest contents; keep an empty placeholder
                self.chest_sync_ready = false;
                self.world.chests.entry(pos).or_default();
                if let Some(NetSession::Client { client, .. }) = self.net.as_mut() {
                    client.send(&crate::net::ClientMsg::ChestGet { x: pos.0, y: pos.1, z: pos.2 });
                }
            } else {
                self.chest_sync_ready = true;
                if !self.world.chests.contains_key(&pos) {
                    // generated chests roll their loot once, on first open; from then on the contents
                    // live in world.chests and are saved with the world
                    let loot = self.generated_chest_loot_at(pos);
                    self.world.chests.insert(pos, loot);
                }
            }
        } else {
            self.chest_sync_ready = false;
        }
        self.inv_ui = ui;
        if matches!(ui, InvUi::Creative) {
            self.creative_scroll = 0;
        }
        self.inventory_open = true;
        self.held_stack = None;
        self.craft_grid = [None; 9];
        self.craft_result = None;
        self.preview_rect = None;
        self.ui_slots.clear();
        self.audio.play(Sfx::UiOpen, None);
        self.release_cursor();
    }

    fn close_inventory(&mut self) {
        self.audio.play(Sfx::UiClose, None);
        self.drag = None;
        if let Some(hs) = self.held_stack.take() {
            self.give_or_drop(hs);
        }
        if let Some(st) = self.anvil_item.take() {
            self.give_or_drop(st);
        }
        // return items left on the crafting grid so nothing is ever lost
        let grid = std::mem::replace(&mut self.craft_grid, [None; 9]);
        for st in grid.into_iter().flatten() {
            self.give_or_drop(st);
        }
        self.craft_result = None;
        self.preview_rect = None;
        self.inventory_open = false;
        self.inv_ui = InvUi::None;
        self.capture_cursor_inner();
    }

    fn toggle_mode(&mut self) {
        self.audio.play(Sfx::UiOpen, None);
        match self.player.mode {
            GameMode::Survival => {
                self.player.mode = GameMode::Creative;
                self.player.health = self.player.max_health;
                let palette: [u8; 9] = [GRASS, DIRT, STONE, COBBLE, OAK_PLANKS, OAK_LOG, GLASS, BRICKS, SAND];
                for (i, &b) in palette.iter().enumerate() {
                    if self.player.inv.slots[i].is_none() {
                        self.player.inv.slots[i] = Some(ItemStack::new(b as u16, 64));
                    }
                }
                self.toast = Some(("CREATIVE MODE - N TO SWITCH BACK".into(), 1.8));
            }
            GameMode::Creative => {
                self.player.mode = GameMode::Survival;
                self.player.flying = false;
                self.player.vel.y = 0.0;
                self.player.damage_flash = 0.0;
                self.toast = Some(("SURVIVAL MODE".into(), 1.8));
            }
        }
    }

    fn try_toggle_fly(&mut self) {
        if self.player.mode != GameMode::Creative {
            self.toast = Some(("FLYING IS ONLY AVAILABLE IN CREATIVE MODE (N)".into(), 1.6));
            return;
        }
        self.player.flying = !self.player.flying;
        self.player.vel.y = 0.0;
        self.toast = Some((if self.player.flying { "FLYING ON".into() } else { "FLYING OFF".into() }, 1.5));
    }

    /// Remove `n` items from the currently selected hotbar slot.
    fn consume_held(&mut self, n: u8) {
        let i = self.player.selected.min(8);
        if let Some(s) = self.player.inv.slots[i].as_mut() {
            s.count = s.count.saturating_sub(n);
            if s.count == 0 {
                self.player.inv.slots[i] = None;
            }
        }
    }

    /// Apply wear to a tool in the selected slot; breaks the tool at zero durability.
    /// Returns true when the tool broke.
    fn update_epochs(&mut self) {
        let cur = crate::epochs::current(|k| self.world.has_achievement(k));
        if cur > self.epoch {
            self.epoch = cur;
            let e = &crate::epochs::EPOCHS[cur as usize];
            self.player.health = self.player.max_health;
            self.player.hunger = 20.0;
            self.toast = Some((format!("NEW EPOCH: {}", e.name), 3.0));
            self.audio.play(Sfx::Craft, None);
            self.audio.play(Sfx::UiOpen, None);
        }
    }

    fn ach(&mut self, key: &str) {
        if self.world.unlock_achievement(key) {
            if let Some(def) = crate::achievements::def(key) {
                self.toast = Some((format!("ACHIEVEMENT: {}", def.name), 2.6));
            }
            self.audio.play(Sfx::Craft, None);
            if self.net_is_host() {
                let by = crate::net::local_name();
                self.broadcast_net(&crate::net::ServerMsg::Achievement { key: key.to_string(), by });
            } else if self.net_is_client() {
                if let Some(NetSession::Client { client, .. }) = self.net.as_mut() {
                    client.send(&crate::net::ClientMsg::Achieve { key: key.to_string() });
                }
            }
        }
    }

    fn ach_item(&mut self, id: u16) {
        if let Some((_, tier)) = items::tool_info(id) {
            self.ach("first_tool");
            if tier == 4 { self.ach("copper_age"); }
            else if tier == 5 { self.ach("obsidian_tools"); }
        }
        match id {
            items::ITEM_IRON_INGOT => self.ach("iron_age"),
            items::ITEM_DIAMOND => self.ach("diamonds"),
            x if x == AMETHYST_BLOCK as u16 => self.ach("amethyst"),
            items::ITEM_DRAGON_EGG => self.ach("dragon"),
            items::ITEM_METEOR_SHARD => self.ach("meteor"),
            _ => {}
        }
    }

    /// On-hit weapon perks: Soulblade (+1.5 HP), Vampirism (+0.5/level) and Blood Rune (+1 HP).
    fn weapon_on_hit(&mut self, held: Option<ItemStack>) {
        let mut heal = 0.0f32;
        if let Some(h) = held {
            if h.id == items::ITEM_SOULBLADE {
                heal += 1.5;
            }
            let vamp = items::ench_level(&h, items::ENCH_LIFESTEAL) as f32;
            if vamp > 0.0 {
                heal += 0.5 * vamp;
            }
        }
        if self.player.inv.has_rune(items::ITEM_RUNE_BLOOD) {
            heal += 1.0;
        }
        if heal > 0.0 && self.player.health > 0.0 && self.player.mode != GameMode::Creative {
            self.player.health = (self.player.health + heal).min(self.player.max_health);
            self.spawn_particles_at(self.player.pos + Vec3::new(0.0, 1.1, 0.0), atlas::t::WOOL_WHITE + 6, 4);
        }
    }

    fn damage_held_tool(&mut self, amount: u16) -> bool {
        let i = self.player.selected.min(8);
        let mut broke = false;
        if let Some(s) = self.player.inv.slots[i].as_mut() {
            if items::is_durable_held(s.id) && s.dur > 0 {
                if items::wears_down(s) {
                    s.dur = s.dur.saturating_sub(amount);
                }
                if s.dur == 0 {
                    broke = true;
                }
            }
        }
        if broke {
            self.player.inv.slots[i] = None;
            self.toast = Some(("TOOL BROKE".into(), 1.6));
        }
        broke
    }

    fn spawn_item_entity(&mut self, pos: Vec3, item: ItemStack, vel: Vec3) {
        if item.count == 0 {
            return;
        }
        if self.net_is_client() {
            // shared drops are authoritative on the host: ask it to spawn the item for everyone
            if let Some(NetSession::Client { client, .. }) = self.net.as_mut() {
                client.send(&crate::net::ClientMsg::ItemSpawnReq {
                    item: to_net_stack(item),
                    x: pos.x, y: pos.y, z: pos.z,
                    vx: vel.x, vy: vel.y, vz: vel.z,
                });
            }
            return;
        }
        let net_id = if self.net_is_host() {
            let id = self.next_item_id.max(1);
            self.next_item_id = self.next_item_id.wrapping_add(1).max(1);
            self.broadcast_net(&crate::net::ServerMsg::ItemSpawn {
                id, item: to_net_stack(item),
                x: pos.x, y: pos.y, z: pos.z,
                vx: vel.x, vy: vel.y, vz: vel.z,
            });
            id
        } else {
            0
        };
        self.item_entities.push(ItemEntity { pos, vel, item, age: 0.0, pickup_delay: 0.35, on_ground: false, net_id });
        if self.item_entities.len() > 300 {
            self.item_entities.remove(0);
        }
    }

    /// Spawn a dropped stack at `pos` with a small random scatter.
    fn scatter_item(&mut self, pos: Vec3, item: ItemStack) {
        let r1 = self.mob_rng.f32();
        let r2 = self.mob_rng.f32();
        let r3 = self.mob_rng.f32();
        let vel = Vec3::new((r1 - 0.5) * 2.6, 2.2 + r2 * 1.8, (r3 - 0.5) * 2.6);
        self.spawn_item_entity(pos, item, vel);
    }

    /// Put a stack into the inventory; whatever does not fit is dropped at the player.
    fn give_or_drop(&mut self, stack: ItemStack) {
        if let Some(left) = self.player.inv.add(stack) {
            let p = self.player.eye() + self.player.forward() * 0.5 - Vec3::new(0.0, 0.6, 0.0);
            self.scatter_item(p, left);
        }
    }

    fn drop_inventory_on_death(&mut self) {
        let center = self.player.pos + Vec3::new(0.0, 1.0, 0.0);
        let mut stacks: Vec<ItemStack> = self.player.inv.slots.iter_mut().filter_map(|s| s.take()).collect();
        stacks.extend(self.player.inv.armor.iter_mut().filter_map(|s| s.take()));
        stacks.extend(self.player.inv.accessories.iter_mut().filter_map(|s| s.take()));
        stacks.extend(self.player.inv.runes.iter_mut().filter_map(|s| s.take()));
        for st in stacks {
            self.scatter_item(center, st);
        }
        if let Some(hs) = self.held_stack.take() {
            self.scatter_item(center, hs);
        }
    }

    /// The click handler for inventory / crafting / furnace / creative-catalog regions.
    fn click_ui_slot(&mut self, slot: UiSlot, right: bool) {
        self.audio.play(Sfx::UiClick, None);
        match slot {
            UiSlot::CreativeBlock(b) => {
                let sel = self.player.selected;
                self.player.inv.slots[sel] = Some(ItemStack::new(b as u16, 64));
            }
            UiSlot::CreativeUp => {
                self.creative_scroll = self.creative_scroll.saturating_sub(4);
            }
            UiSlot::CreativeDown => {
                self.creative_scroll = self.creative_scroll.saturating_add(4);
            }
            UiSlot::AnvilSlot => {
                slot_interact(&mut self.held_stack, &mut self.anvil_item, right);
            }
            UiSlot::AnvilEnchant(k) => {
                if !right {
                    self.apply_anvil_enchant(k);
                }
            }
            UiSlot::QuestOffer(i) => {
                if !right {
                    self.accept_quest_offer(i);
                }
            }
            UiSlot::QuestClaim => {
                if !right {
                    self.claim_quest();
                }
            }
            UiSlot::QuestAbandon => {
                if !right {
                    self.abandon_quest();
                }
            }
            UiSlot::InvSlot(i) => {
                if !right {
                    let shift = self.keys.contains(&KeyCode::ShiftLeft) || self.keys.contains(&KeyCode::ShiftRight);
                    if shift && self.held_stack.is_none() {
                        self.inv_quick_move(i);
                    } else {
                        self.click_inv_slot(i);
                    }
                }
            }
            UiSlot::CraftSlot(i) => self.click_craft_slot(i, right),
            UiSlot::CraftOutput => {
                let shift = self.keys.contains(&KeyCode::ShiftLeft) || self.keys.contains(&KeyCode::ShiftRight);
                if shift && !right && self.held_stack.is_none() {
                    self.quick_craft_output();
                } else {
                    self.click_craft_output(right);
                }
            }
            UiSlot::FurnaceSlot(k) => {
                if !right {
                    let before = self.held_stack;
                    self.click_furnace_slot(k);
                    if k == 2 {
                        if let Some(h) = self.held_stack {
                            if before.map_or(true, |b| b.id != h.id || b.count != h.count) { self.ach_item(h.id); }
                        }
                    }
                }
            }
            UiSlot::ChestSlot(k) => {
                let shift = self.keys.contains(&KeyCode::ShiftLeft) || self.keys.contains(&KeyCode::ShiftRight);
                if shift && !right && self.held_stack.is_none() {
                    self.chest_quick_move(k as usize);
                } else {
                    self.click_chest_slot(k, right);
                }
            }
            UiSlot::BackpackSlot(k) => {
                let shift = self.keys.contains(&KeyCode::ShiftLeft) || self.keys.contains(&KeyCode::ShiftRight);
                if shift && !right && self.held_stack.is_none() {
                    self.backpack_quick_move(k as usize);
                } else {
                    self.click_backpack_slot(k, right);
                }
            }
            UiSlot::TradeOffer(i) => self.click_trade_offer(i),
            UiSlot::CaravanOffer(i) => self.click_caravan_offer(i),
            UiSlot::ArmorSlot(k) => self.click_armor_slot(k, right),
            UiSlot::AccessorySlot(k) => self.click_accessory_slot(k, right),
            UiSlot::RuneSlot(k) => self.click_rune_slot(k, right),
            UiSlot::AnvilReforge => self.apply_anvil_reforge(),
            UiSlot::SkillUp(k) => self.click_skill_up(k),
            UiSlot::NpcChoice(i) => self.click_npc_choice(i),
            UiSlot::SkinColor(_, _) | UiSlot::SkinDone => self.click_editor_slot(slot),
            _ => {}
        }
    }

    fn craft_dim(&self) -> usize {
        if matches!(self.inv_ui, InvUi::Survival { table: true }) { 3 } else { 2 }
    }

    /// Click a slot of the crafting grid: left = place/merge/pick the whole stack, right = place one item.
    fn click_craft_slot(&mut self, i: usize, right: bool) {
        let dim = self.craft_dim();
        if i >= dim * dim {
            return;
        }
        match self.held_stack {
            None => {
                self.held_stack = self.craft_grid[i].take();
            }
            Some(mut h) => {
                if right {
                    // place exactly one item
                    match self.craft_grid[i].as_mut() {
                        None => {
                            self.craft_grid[i] = Some(ItemStack { id: h.id, count: 1, dur: h.dur, ench: h.ench });
                            h.count -= 1;
                            self.held_stack = if h.count == 0 { None } else { Some(h) };
                        }
                        Some(g) if g.id == h.id && g.dur == h.dur && g.count < items::item_props(g.id).max_stack => {
                            g.count += 1;
                            h.count -= 1;
                            self.held_stack = if h.count == 0 { None } else { Some(h) };
                        }
                        _ => {}
                    }
                } else {
                    match self.craft_grid[i] {
                        None => {
                            self.craft_grid[i] = Some(h);
                            self.held_stack = None;
                        }
                        Some(mut g) => {
                            let max = items::item_props(h.id).max_stack;
                            if g.id == h.id && g.dur == h.dur && max > 1 {
                                let room = max.saturating_sub(g.count).min(h.count);
                                g.count += room;
                                h.count -= room;
                                self.craft_grid[i] = Some(g);
                                self.held_stack = if h.count == 0 { None } else { Some(h) };
                            } else {
                                self.craft_grid[i] = Some(h);
                                self.held_stack = Some(g);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Shift-click the crafting result slot: craft repeatedly while the grid still matches a
    /// recipe and the inventory has room, moving every crafted stack straight into the inventory.
    fn quick_craft_output(&mut self) {
        let dim = self.craft_dim();
        if let Some((result, crafts)) = quick_craft_grid(&mut self.craft_grid, dim, &mut self.player.inv) {
            let total = result.count as u32 * crafts as u32;
            self.ach_item(result.id);
            self.audio.play(Sfx::Craft, None);
            self.toast = Some((format!("CRAFTED {}x {}", total, items::item_props(result.id).name), 1.4));
        }
    }

    /// Click the crafting result slot: takes / merges one craft if the grid matches a recipe.
    fn click_craft_output(&mut self, _right: bool) {
        let dim = self.craft_dim();
        let Some(idx) = items::match_recipe(&self.craft_grid, dim) else { return };
        let result = items::recipes()[idx].result;
        let can_take = match self.held_stack {
            None => true,
            Some(h) => {
                let max = items::item_props(h.id).max_stack as u16;
                h.id == result.id && h.dur == result.dur && max > 1 && (h.count as u16 + result.count as u16) <= max
            }
        };
        if !can_take {
            return;
        }
        // consume one item from every filled grid cell
        for cell in self.craft_grid.iter_mut() {
            if let Some(s) = cell {
                s.count -= 1;
                if s.count == 0 {
                    *cell = None;
                }
            }
        }
        match self.held_stack.as_mut() {
            None => self.held_stack = Some(result),
            Some(h) => h.count += result.count,
        }
        self.ach_item(result.id);
        self.audio.play(Sfx::Craft, None);
    }

    fn drag_get(&self, slot: UiSlot) -> Option<ItemStack> {
        match slot {
            UiSlot::InvSlot(i) => self.player.inv.slots.get(i).copied().flatten(),
            UiSlot::CraftSlot(i) => self.craft_grid.get(i).copied().flatten(),
            UiSlot::ChestSlot(k) => {
                let InvUi::Chest(pos) = self.inv_ui else { return None };
                self.world.chests.get(&pos).and_then(|c| c.slots.get(k as usize).copied().flatten())
            }
            UiSlot::BackpackSlot(k) => self.player.backpack.get(k as usize).copied().flatten(),
            _ => None,
        }
    }

    fn drag_set(&mut self, slot: UiSlot, st: Option<ItemStack>) {
        match slot {
            UiSlot::InvSlot(i) => {
                if i < self.player.inv.slots.len() {
                    self.player.inv.slots[i] = st;
                }
            }
            UiSlot::CraftSlot(i) => {
                if i < self.craft_grid.len() {
                    self.craft_grid[i] = st;
                }
            }
            UiSlot::ChestSlot(k) => {
                let InvUi::Chest(pos) = self.inv_ui else { return };
                if let Some(c) = self.world.chests.get_mut(&pos) {
                    if (k as usize) < c.slots.len() {
                        c.slots[k as usize] = st;
                    }
                }
            }
            UiSlot::BackpackSlot(k) => {
                if (k as usize) < self.player.backpack.len() {
                    self.player.backpack[k as usize] = st;
                }
            }
            _ => {}
        }
    }

    fn finish_drag(&mut self) {
        let Some(drag) = self.drag.take() else { return };
        if !drag.moved || drag.slots.len() < 2 {
            self.click_ui_slot(drag.start, drag.right);
            return;
        }
        let ui = self.inv_ui;
        let slots: Vec<UiSlot> = drag.slots.iter().copied().filter(|&s| drag_slot_allowed(s, ui)).collect();
        if slots.len() < 2 {
            self.click_ui_slot(drag.start, drag.right);
            return;
        }
        if let Some(mut held) = self.held_stack {
            let (id, dur, ench) = (held.id, held.dur, held.ench);
            let max_stack = items::item_props(id).max_stack;
            let mut caps: Vec<(UiSlot, u8, usize)> = Vec::new();
            for &slot in &slots {
                let cur = self.drag_get(slot);
                let cap = match cur {
                    None => max_stack,
                    Some(st) if st.id == id && st.dur == dur && st.ench == ench => max_stack.saturating_sub(st.count),
                    _ => 0,
                };
                if cap > 0 {
                    caps.push((slot, cur.map_or(0, |st| st.count), cap as usize));
                }
            }
            if caps.is_empty() {
                return;
            }
            let alloc = allocate_drag(held.count as usize, &caps.iter().map(|c| c.2).collect::<Vec<_>>(), drag.right);
            let mut placed = 0u8;
            for (i, &(slot, existing, _)) in caps.iter().enumerate() {
                let put = alloc[i] as u8;
                if put > 0 {
                    self.drag_set(slot, Some(ItemStack { id, count: existing + put, dur, ench }));
                    placed += put;
                }
            }
            held.count -= placed;
            self.held_stack = if held.count == 0 { None } else { Some(held) };
            if placed > 0 {
                self.audio.play(Sfx::UiClick, None);
            }
            return;
        }
        // no held stack: split the origin stack across the other slots dragged over
        let Some(mut src) = self.drag_get(drag.start) else { return };
        let targets: Vec<UiSlot> = slots.iter().copied().filter(|&s| s != drag.start).collect();
        if targets.is_empty() || src.count <= 1 {
            self.click_ui_slot(drag.start, drag.right);
            return;
        }
        let (id, dur, ench) = (src.id, src.dur, src.ench);
        let max_stack = items::item_props(id).max_stack;
        let mut caps: Vec<(UiSlot, u8, usize)> = Vec::new();
        for &slot in &targets {
            let cur = self.drag_get(slot);
            let cap = match cur {
                None => max_stack,
                Some(st) if st.id == id && st.dur == dur && st.ench == ench => max_stack.saturating_sub(st.count),
                _ => 0,
            };
            if cap > 0 {
                caps.push((slot, cur.map_or(0, |st| st.count), cap as usize));
            }
        }
        if caps.is_empty() {
            self.click_ui_slot(drag.start, drag.right);
            return;
        }
        let alloc = allocate_drag(src.count as usize, &caps.iter().map(|c| c.2).collect::<Vec<_>>(), drag.right);
        let mut placed = 0u8;
        for (i, &(slot, existing, _)) in caps.iter().enumerate() {
            let put = alloc[i] as u8;
            if put > 0 {
                self.drag_set(slot, Some(ItemStack { id, count: existing + put, dur, ench }));
                placed += put;
            }
        }
        if placed == 0 {
            self.click_ui_slot(drag.start, drag.right);
            return;
        }
        src.count -= placed;
        self.drag_set(drag.start, if src.count == 0 { None } else { Some(src) });
        self.audio.play(Sfx::UiClick, None);
    }

    /// Move a stack between the hotbar (0..9) and the 27-slot storage (9..36),
    /// merging into matching stacks first (Shift+click).
    fn inv_quick_move(&mut self, i: usize) {
        if i >= items::INV_SIZE {
            return;
        }
        let Some(mut st) = self.player.inv.slots[i].take() else { return };
        let (from, to): (usize, usize) = if i < 9 { (9, 36) } else { (0, 9) };
        let max = items::item_props(st.id).max_stack;
        if max > 1 {
            for j in from..to {
                if st.count == 0 {
                    break;
                }
                if let Some(s) = self.player.inv.slots[j].as_mut() {
                    if s.id == st.id && s.dur == st.dur {
                        let room = max.saturating_sub(s.count);
                        let put = room.min(st.count);
                        s.count += put;
                        st.count -= put;
                    }
                }
            }
        }
        if st.count > 0 {
            for j in from..to {
                if self.player.inv.slots[j].is_none() {
                    self.player.inv.slots[j] = Some(st);
                    st.count = 0;
                    break;
                }
            }
        }
        if st.count > 0 {
            self.player.inv.slots[i] = Some(st);
        }
    }

    fn chest_quick_move(&mut self, k: usize) {
        let InvUi::Chest(pos) = self.inv_ui else { return };
        let Some(mut st) = self
            .world
            .chests
            .get_mut(&pos)
            .and_then(|c| c.slots.get_mut(k))
            .and_then(|s| s.take())
        else {
            return;
        };
        if let Some(left) = self.player.inv.add(st) {
            st = left;
            if let Some(ch) = self.world.chests.get_mut(&pos) {
                if let Some(slot) = ch.slots.get_mut(k) {
                    *slot = Some(st);
                }
            }
        }
    }

    fn backpack_quick_move(&mut self, k: usize) {
        let Some(st) = self.player.backpack.get_mut(k).and_then(|s| s.take()) else { return };
        if let Some(left) = self.player.inv.add(st) {
            if let Some(slot) = self.player.backpack.get_mut(k) {
                *slot = Some(left);
            }
        }
    }

    fn click_inv_slot(&mut self, i: usize) {
        if i >= items::INV_SIZE {
            return;
        }
        let slot = self.player.inv.slots[i];
        match (self.held_stack, slot) {
            (None, Some(s)) => {
                self.held_stack = Some(s);
                self.player.inv.slots[i] = None;
            }
            (None, None) => {}
            (Some(h), None) => {
                self.player.inv.slots[i] = Some(h);
                self.held_stack = None;
            }
            (Some(mut h), Some(s)) => {
                let max = items::item_props(h.id).max_stack;
                if h.id == s.id && h.dur == s.dur && max > 1 {
                    let room = max.saturating_sub(s.count);
                    let put = room.min(h.count);
                    if put > 0 {
                        if let Some(dst) = self.player.inv.slots[i].as_mut() {
                            dst.count += put;
                        }
                        h.count -= put;
                    }
                    self.held_stack = if h.count == 0 { None } else { Some(h) };
                } else {
                    self.player.inv.slots[i] = Some(h);
                    self.held_stack = Some(s);
                }
            }
        }
    }

    /// Click a chest slot: LMB takes/places/merges/swaps, RMB places a single item into an empty slot.
    fn click_chest_slot(&mut self, k: u8, right: bool) {
        let InvUi::Chest(pos) = self.inv_ui else { return };
        let Some(chest) = self.world.chests.get_mut(&pos) else { return };
        let Some(slot) = chest.slots.get_mut(k as usize) else { return };
        slot_interact(&mut self.held_stack, slot, right);
    }

    fn click_backpack_slot(&mut self, k: u8, right: bool) {
        let Some(slot) = self.player.backpack.get_mut(k as usize) else { return };
        slot_interact(&mut self.held_stack, slot, right);
    }

    fn click_furnace_slot(&mut self, k: u8) {
        let InvUi::Furnace(pos) = self.inv_ui else { return };
        let Some(f) = self.world.furnaces.get_mut(&pos) else { return };
        // move the held stack into a furnace slot: merge same items, otherwise swap (never delete items)
        fn place_into(held: &mut Option<ItemStack>, slot: &mut Option<ItemStack>, accepts: fn(u16) -> bool, reject: &'static str, toast: &mut Option<(String, f32)>) {
            match (*held, *slot) {
                (None, cur) => {
                    *held = cur;
                    *slot = None;
                }
                (Some(h), None) => {
                    if accepts(h.id) {
                        *slot = Some(h);
                        *held = None;
                    } else {
                        *toast = Some((reject.into(), 1.2));
                    }
                }
                (Some(mut h), Some(mut cur)) => {
                    if h.id == cur.id && h.dur == cur.dur && item_max(h.id) > 1 {
                        let room = item_max(h.id) - cur.count;
                        let put = room.min(h.count);
                        cur.count += put;
                        h.count -= put;
                        *slot = Some(cur);
                        *held = if h.count == 0 { None } else { Some(h) };
                    } else if accepts(h.id) {
                        *slot = Some(h);
                        *held = Some(cur);
                    } else {
                        *toast = Some((reject.into(), 1.2));
                    }
                }
            }
        }
        fn item_max(id: u16) -> u8 {
            items::item_props(id).max_stack
        }
        match k {
            0 => place_into(
                &mut self.held_stack,
                &mut f.input,
                |id| items::smelt_result(id).is_some(),
                "CANNOT SMELT THIS",
                &mut self.toast,
            ),
            1 => place_into(
                &mut self.held_stack,
                &mut f.fuel,
                |id| items::fuel_value(id).is_some(),
                "NOT A FUEL",
                &mut self.toast,
            ),
            _ => {
                // output: take or merge into held stack
                if let Some(out) = f.output {
                    match &mut self.held_stack {
                        None => {
                            self.held_stack = Some(out);
                            f.output = None;
                        }
                        Some(h) if h.id == out.id => {
                            let max = items::item_props(h.id).max_stack as u16;
                            let room = max.saturating_sub(h.count as u16).min(out.count as u16);
                            if room > 0 {
                                h.count += room as u8;
                                let rest = out.count - room as u8;
                                f.output = if rest == 0 { None } else { Some(ItemStack { id: out.id, count: rest, dur: out.dur, ench: out.ench }) };
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    fn update_item_entities(&mut self, dt: f32) -> (usize, Vec<u16>) {
        let mut picked = 0usize;
        let mut picked_ids: Vec<u16> = Vec::new();
        let client = self.net_is_client();
        let mut removed_net: Vec<u32> = Vec::new();
        let mut pickup_reqs: Vec<u32> = Vec::new();
        {
            let Renderer { item_entities, world, player, .. } = self;
            let center = player.pos + Vec3::new(0.0, 0.9, 0.0);
            let survival = player.mode == GameMode::Survival;
            for e in item_entities.iter_mut() {
                e.age += dt;
                e.pickup_delay = (e.pickup_delay - dt).max(0.0);
                let to_player = center - e.pos;
                let d = to_player.length();
                if survival && e.pickup_delay <= 0.0 && d < ITEM_PICKUP_RADIUS {
                    // magnet toward the player, pick up when close enough
                    let step = to_player.normalize_or_zero() * (9.0 * dt).min(d);
                    e.pos += step;
                    if d < 0.9 {
                        if client {
                            if e.net_id != 0 {
                                pickup_reqs.push(e.net_id);
                                e.pickup_delay = 0.5;
                            }
                        } else {
                            e.pickup_delay = -1.0;
                        }
                    }
                    continue;
                }
                if e.on_ground {
                    // gentle idle bob is only visual; stay put
                    continue;
                }
                e.vel.y -= ITEM_GRAVITY * dt;
                let nx = e.pos.x + e.vel.x * dt;
                let ny = e.pos.y + e.vel.y * dt;
                let nz = e.pos.z + e.vel.z * dt;
                let ground_solid = is_solid(world.get_block(nx.floor() as i32, (ny - 0.16).floor() as i32, nz.floor() as i32));
                if e.vel.y < 0.0 && ground_solid {
                    e.pos = Vec3::new(nx, (ny - 0.16).floor() + 1.0 + 0.17, nz);
                    e.vel = Vec3::ZERO;
                    e.on_ground = true;
                } else if is_solid(world.get_block(nx.floor() as i32, ny.floor() as i32, nz.floor() as i32)) {
                    e.vel = Vec3::new(0.0, 0.0, 0.0);
                    e.on_ground = true;
                } else {
                    e.pos = Vec3::new(nx, ny, nz);
                }
            }
            // pickups (host/local only; clients get items via GiveItem after host confirms)
            if !client {
                let mut i = 0;
                while i < item_entities.len() {
                    if item_entities[i].pickup_delay < 0.0 {
                        let stack = item_entities[i].item;
                        match player.inv.add(stack) {
                            None => {
                                picked += 1;
                                picked_ids.push(stack.id);
                                if item_entities[i].net_id != 0 {
                                    removed_net.push(item_entities[i].net_id);
                                }
                                item_entities.remove(i);
                                continue;
                            }
                            Some(left) => {
                                if left.count != stack.count {
                                    picked += 1;
                                    picked_ids.push(stack.id);
                                }
                                item_entities[i].item = left;
                                item_entities[i].pickup_delay = 0.6;
                            }
                        }
                    }
                    i += 1;
                }
            }
            item_entities.retain(|e| e.age < ITEM_LIFETIME && e.pos.y > -40.0);
        }
        for id in removed_net {
            self.broadcast_net(&crate::net::ServerMsg::ItemRemove { id });
        }
        if !pickup_reqs.is_empty() {
            if let Some(NetSession::Client { client, .. }) = self.net.as_mut() {
                for id in pickup_reqs {
                    client.send(&crate::net::ClientMsg::ItemPickup { id });
                }
            }
        }
        (picked, picked_ids)
    }

    /// Redstone-2 devices: proximity sensors (scan player/creatures) and armed spike traps.
    fn tick_redstone_devices(&mut self, dt: f32) {
        self.sensor_timer -= dt;
        if self.sensor_timer <= 0.0 {
            self.sensor_timer = 0.25;
            let p = self.player.pos;
            let (px, py, pz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
            let near: Vec<(i32, i32, i32)> = self.world.redstone_cells.iter().copied()
                .filter(|&(x, y, z)| (x - px).abs() <= 12 && (y - py).abs() <= 8 && (z - pz).abs() <= 12)
                .collect();
            let mut changes: Vec<(i32, i32, i32, bool)> = Vec::new();
            for (x, y, z) in near {
                let id = self.world.get_block(x, y, z);
                if id != PROX_SENSOR && id != PROX_SENSOR_ON {
                    continue;
                }
                let c = Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
                let mut active = p.distance(c) < 6.0;
                if !active {
                    active = self.mobs.iter().any(|m| m.health > 0.0
                            && Vec3::new(m.pos.x, m.pos.y + 0.5, m.pos.z).distance(c) < 5.0)
                        || self.villagers.iter().any(|v| v.health > 0.0
                            && Vec3::new(v.pos.x, v.pos.y + 0.5, v.pos.z).distance(c) < 5.0)
                        || self.wanderers.iter().any(|w| w.pos.distance(c) < 5.0);
                }
                if (id == PROX_SENSOR_ON) != active {
                    changes.push((x, y, z, active));
                }
            }
            if !self.net_is_client() {
                for (x, y, z, on) in changes {
                    if self.world.set_sensor(x, y, z, on) {
                        let nid = self.world.get_block(x, y, z);
                        self.net_block_changed(x, y, z, nid);
                    }
                }
            }
        }
        // armed spike traps hurt the player and nearby creatures
        self.spike_cd = (self.spike_cd - dt).max(0.0);
        let p = self.player.pos;
        let (px, py, pz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        for dy in [0, -1] {
            let (bx, by, bz) = (px, py + dy, pz);
            if self.world.get_block(bx, by, bz) == SPIKE_TRAP_ARMED
                && p.x >= bx as f32 - 0.15 && p.x <= bx as f32 + 1.15
                && p.z >= bz as f32 - 0.15 && p.z <= bz as f32 + 1.15
                && p.y >= by as f32 - 0.3 && p.y <= by as f32 + 1.35
            {
                if self.spike_cd <= 0.0 {
                    self.player.damage(3.0);
                    self.spike_cd = 0.8;
                    self.audio.play(Sfx::PlayerHurt, None);
                    self.spawn_particles_at(Vec3::new(bx as f32 + 0.5, by as f32 + 0.6, bz as f32 + 0.5), atlas::t::IRON_INGOT, 4);
                }
                break;
            }
        }
        if !self.net_is_client() {
            for m in self.mobs.iter_mut() {
                if m.health <= 0.0 || m.hurt_timer > 0.0 || m.ridden {
                    continue;
                }
                let (bx, bz) = (m.pos.x.floor() as i32, m.pos.z.floor() as i32);
                let by = (m.pos.y - 0.01).floor() as i32;
                if self.world.get_block(bx, by, bz) == SPIKE_TRAP_ARMED
                    || self.world.get_block(bx, by - 1, bz) == SPIKE_TRAP_ARMED
                {
                    m.health -= 2.0;
                    m.hurt_timer = 0.35;
                }
            }
            for v in self.villagers.iter_mut() {
                if v.health <= 0.0 || v.hurt_timer > 0.0 {
                    continue;
                }
                let (bx, bz) = (v.pos.x.floor() as i32, v.pos.z.floor() as i32);
                let by = (v.pos.y - 0.01).floor() as i32;
                if self.world.get_block(bx, by, bz) == SPIKE_TRAP_ARMED
                    || self.world.get_block(bx, by - 1, bz) == SPIKE_TRAP_ARMED
                {
                    v.health -= 2.0;
                    v.hurt_timer = 0.35;
                }
            }
        }
    }

    fn open_npc_dialogue(&mut self, idx: usize) {
        if idx >= self.wanderers.len() {
            return;
        }
        let (name, kind, seed) = {
            let w = &self.wanderers[idx];
            (w.name().to_string(), w.kind, w.seed)
        };
        self.dialogue_npc = Some(idx);
        self.dialogue_line = format!("{}: {}", name, kind.greeting(seed));
        self.open_inventory(InvUi::Dialogue);
    }

    fn find_rumor(&mut self) -> String {
        let p = self.player.pos;
        let (px, pz) = (p.x.floor() as i32, p.z.floor() as i32);
        let mut best: Option<(f32, &'static str, i32, i32)> = None;
        {
            let mut consider = |name: &'static str, x: i32, z: i32, best: &mut Option<(f32, &'static str, i32, i32)>| {
                let dx = (x - px) as f32;
                let dz = (z - pz) as f32;
                let d = (dx * dx + dz * dz).sqrt();
                if d > 24.0 && best.map_or(true, |(bd, _, _, _)| d < bd) {
                    *best = Some((d, name, x, z));
                }
            };
            use crate::world::*;
            for rz in -3..=3 {
                for rx in -3..=3 {
                    if let Some((vx, vz, _)) = self.world.village_site(rx, rz) {
                        consider("VILLAGE", vx, vz, &mut best);
                    }
                }
            }
            let scan = |cell: i32, range: i32, cx: i32, cz: i32| -> Vec<(i32, i32)> {
                let gx = cx.div_euclid(cell);
                let gz = cz.div_euclid(cell);
                let mut v = Vec::new();
                for dz in -range..=range {
                    for dx in -range..=range {
                        v.push((gx + dx, gz + dz));
                    }
                }
                v
            };
            for (gx, gz) in scan(CRYPT_CELL, 2, px, pz) {
                if let Some((x, z, _)) = self.world.crypt_site(gx, gz) { consider("ANCIENT CRYPT", x, z, &mut best); }
            }
            for (gx, gz) in scan(ARENA_CELL, 2, px, pz) {
                if let Some((x, z, _)) = self.world.arena_site(gx, gz) { consider("TRIAL ARENA", x, z, &mut best); }
            }
            for (gx, gz) in scan(COLOSSEUM_CELL, 2, px, pz) {
                if let Some((x, z, _)) = self.world.colosseum_site(gx, gz) { consider("COLOSSEUM", x, z, &mut best); }
            }
            for (gx, gz) in scan(FORGE_CELL, 2, px, pz) {
                if let Some((x, z, _)) = self.world.forge_site(gx, gz) { consider("OBSIDIAN FORGE", x, z, &mut best); }
            }
            for (gx, gz) in scan(VAULT_CELL, 2, px, pz) {
                if let Some((x, z, _)) = self.world.crystal_vault_site(gx, gz) { consider("CRYSTAL VAULT", x, z, &mut best); }
            }
            for (gx, gz) in scan(DEEP_FORGE_CELL, 2, px, pz) {
                if let Some((x, z, _)) = self.world.deep_forge_site(gx, gz) { consider("DEEP FORGE", x, z, &mut best); }
            }
            for (gx, gz) in scan(TRADEPOST_CELL, 2, px, pz) {
                if let Some((x, z, _)) = self.world.tradepost_site(gx, gz) { consider("TRADING POST", x, z, &mut best); }
            }
            for (gx, gz) in scan(HERMIT_CELL, 2, px, pz) {
                if let Some((x, z, _)) = self.world.hermit_site(gx, gz) { consider("HERMIT HUT", x, z, &mut best); }
            }
        }
        if let Some((d, name, x, z)) = best {
            let dir = items::compass_direction(x as f32 - p.x, z as f32 - p.z);
            format!("Rumor: {} lies {} about {:.0}m from here.", name, dir, d)
        } else {
            "The roads are quiet... no landmarks nearby that I know of.".to_string()
        }
    }

    fn click_npc_choice(&mut self, i: u8) {
        let Some(idx) = self.dialogue_npc else { return };
        if idx >= self.wanderers.len() {
            self.close_inventory();
            return;
        }
        match i {
            0 => {
                let (kind, seed, name) = {
                    let w = &self.wanderers[idx];
                    (w.kind, w.seed, w.name().to_string())
                };
                self.caravan_offers = npcs::shop_offers(kind, seed);
                self.shop_title = format!("{} - SHOP", name);
                self.inv_ui = InvUi::Caravan;
                self.audio.play(Sfx::UiClick, None);
            }
            1 => {
                self.dialogue_line = self.find_rumor();
                self.audio.play(Sfx::UiClick, None);
            }
            2 => {
                if let Some((need, reward)) = self.npc_task {
                    if self.player.inv.count(need.id) >= need.count as u32 {
                        self.player.inv.remove_item(need.id, need.count as u32);
                        self.give_or_drop(reward);
                        self.toast = Some((format!("TASK COMPLETE: +{}x {}", reward.count, items::item_props(reward.id).name), 2.2));
                        self.ach("npc_errand");
                        self.audio.play(Sfx::Craft, None);
                        self.npc_task = None;
                        self.dialogue_line = "My thanks, friend. Well done!".to_string();
                    } else {
                        self.dialogue_line = format!(
                            "Still need {}x {} (you have {}).",
                            need.count,
                            items::item_props(need.id).name,
                            self.player.inv.count(need.id)
                        );
                        self.audio.play(Sfx::CraftFail, None);
                    }
                } else {
                    let seed = npcs::task_seed(
                        self.world.seed,
                        idx as i32,
                        self.world.season_index() as i32,
                        self.wanderers[idx].seed as i32,
                    );
                    let (need, reward) = npcs::pick_task(seed);
                    self.dialogue_line = format!(
                        "Bring me {}x {}. I will pay {}x {}.",
                        need.count,
                        items::item_props(need.id).name,
                        reward.count,
                        items::item_props(reward.id).name
                    );
                    self.npc_task = Some((need, reward));
                    self.audio.play(Sfx::UiClick, None);
                }
            }
            _ => self.close_inventory(),
        }
    }

    fn build_dialogue_ui(&mut self, w: f32, h: f32, u: f32) {
        let Some(idx) = self.dialogue_npc else { return };
        if idx >= self.wanderers.len() {
            self.inv_ui = InvUi::None;
            return;
        }
        let name = self.wanderers[idx].name().to_string();
        let pad = 16.0 * u;
        let row_h = 36.0 * u;
        let row_gap = 6.0 * u;
        let pw = 620.0 * u;
        let ph = pad + 34.0 * u + 62.0 * u + 4.0 * (row_h + row_gap) + pad;
        let px0 = (w - pw) * 0.5;
        let py0 = (h - ph) * 0.5;
        self.mc_panel(px0, py0, pw, ph, u);
        self.hud.text(px0 + pad, py0 + 10.0 * u, &name, 1.6 * u, rgba(0.22, 0.22, 0.22, 1.0));
        // wrap the dialogue line into up to two lines of ~66 chars
        let line = self.dialogue_line.clone();
        let mut parts: Vec<String> = Vec::new();
        let mut rest = line.as_str();
        while !rest.is_empty() && parts.len() < 2 {
            let take = rest.char_indices().nth(66).map(|(i, _)| i).unwrap_or(rest.len());
            parts.push(rest[..take].to_string());
            rest = rest[take..].trim_start();
        }
        for (k, part) in parts.iter().enumerate() {
            self.hud.text(px0 + pad, py0 + 34.0 * u + k as f32 * 24.0 * u, part, 1.05 * u, rgba(0.12, 0.12, 0.14, 0.95));
        }
        let task_label = if let Some((need, reward)) = self.npc_task {
            let have = self.player.inv.count(need.id);
            if have >= need.count as u32 {
                format!("DELIVER: {}x {}  ->  {}x {}", need.count, items::item_props(need.id).name, reward.count, items::item_props(reward.id).name)
            } else {
                format!("TASK: BRING {}x {} ({}/{})", need.count, items::item_props(need.id).name, have, need.count)
            }
        } else {
            "ASK FOR A TASK".to_string()
        };
        let choices = [
            "TRADE - BUY AND SELL".to_string(),
            "RUMORS - ASK ABOUT LANDMARKS".to_string(),
            task_label,
            "LEAVE".to_string(),
        ];
        let mut y = py0 + pad + 34.0 * u + 66.0 * u;
        let rw = pw - pad * 2.0;
        let (mx, my) = self.cursor_pos;
        for (i, label) in choices.iter().enumerate() {
            let x = px0 + pad;
            let hovered = mx >= x && mx <= x + rw && my >= y && my <= y + row_h;
            self.hud.rect(x, y, rw, row_h, if hovered { rgba(0.30, 0.50, 0.24, 0.34) } else { rgba(0.0, 0.0, 0.0, 0.16) });
            self.hud.frame(x, y, rw, row_h, 1.0 * u, if hovered { rgba(0.2, 0.4, 0.15, 0.9) } else { rgba(0.0, 0.0, 0.0, 0.3) });
            self.hud.text(x + 10.0 * u, y + 9.0 * u, label, 1.1 * u, rgba(0.12, 0.12, 0.16, 1.0));
            self.ui_slots.push((x, y, rw, row_h, UiSlot::NpcChoice(i as u8)));
            y += row_h + row_gap;
        }
        self.hud.text_centered(w * 0.5, py0 + ph + 14.0 * u, "LMB: CHOOSE   -   E / ESC: CLOSE", 1.1 * u, rgba(1.0, 1.0, 1.0, 0.9));
    }

    fn update_wanderers(&mut self, dt: f32) {
        let p = self.player.pos;
        for w in self.wanderers.iter_mut() {
            w.phase += dt;
            let to = p - w.pos;
            let d = Vec3::new(to.x, 0.0, to.z).length();
            if d < 10.0 && d > 0.01 {
                let target = to.x.atan2(to.z);
                let mut diff = target - w.yaw;
                while diff > std::f32::consts::PI { diff -= std::f32::consts::TAU; }
                while diff < -std::f32::consts::PI { diff += std::f32::consts::TAU; }
                w.yaw += diff * (1.0 - (-5.0 * dt).exp());
            }
            if w.timer > 0.0 {
                w.timer -= dt;
            }
        }
        self.wanderers.retain(|w| {
            let d = w.pos.distance(p);
            if w.timer > 0.0 { d < 110.0 } else { d < 150.0 }
        });
        // persistent NPCs at trading posts and hermit huts
        self.wander_spawn_timer -= dt;
        if self.wander_spawn_timer <= 0.0 {
            self.wander_spawn_timer = 0.5;
            let (px, pz) = (p.x.floor() as i32, p.z.floor() as i32);
            let mut want: Vec<Wanderer> = Vec::new();
            let c = crate::world::TRADEPOST_CELL;
            let (gx0, gx1) = ((px - 90).div_euclid(c), (px + 90).div_euclid(c));
            let (gz0, gz1) = ((pz - 90).div_euclid(c), (pz + 90).div_euclid(c));
            for gz in gz0..=gz1 {
                for gx in gx0..=gx1 {
                    if let Some((wx, wz, gy)) = self.world.tradepost_site(gx, gz) {
                        let key = (gx, gz, 0u8);
                        if !self.wanderers.iter().any(|w| w.site == Some(key)) && !want.iter().any(|w| w.site == Some(key)) {
                            let seed = (wx as u32).wrapping_mul(31) ^ (wz as u32) ^ 0x5EED;
                            want.push(Wanderer {
                                kind: NpcKind::Merchant,
                                pos: Vec3::new(wx as f32 + 0.5, gy as f32 + 1.02, wz as f32 + 0.5),
                                yaw: 0.0,
                                phase: 0.0,
                                timer: 0.0,
                                seed,
                                site: Some(key),
                            });
                        }
                    }
                }
            }
            let c = crate::world::HERMIT_CELL;
            let (gx0, gx1) = ((px - 90).div_euclid(c), (px + 90).div_euclid(c));
            let (gz0, gz1) = ((pz - 90).div_euclid(c), (pz + 90).div_euclid(c));
            for gz in gz0..=gz1 {
                for gx in gx0..=gx1 {
                    if let Some((wx, wz, gy)) = self.world.hermit_site(gx, gz) {
                        let key = (gx, gz, 1u8);
                        if !self.wanderers.iter().any(|w| w.site == Some(key)) && !want.iter().any(|w| w.site == Some(key)) {
                            let seed = (wx as u32).wrapping_mul(17) ^ (wz as u32) ^ 0x4E47;
                            want.push(Wanderer {
                                kind: NpcKind::Hermit,
                                pos: Vec3::new(wx as f32 + 0.5, gy as f32 + 1.02, wz as f32 + 0.5),
                                yaw: 0.0,
                                phase: 0.0,
                                timer: 0.0,
                                seed,
                                site: Some(key),
                            });
                        }
                    }
                }
            }
            self.wanderers.extend(want);
        }
        // rare roaming merchant / hermit encounter
        self.wander_event_cd -= dt;
        if self.wander_event_cd <= 0.0 {
            self.wander_event_cd = 20.0;
            let over = self.world.dimension == Dimension::Overworld && !self.in_menu && !self.net_is_client();
            let has_temp = self.wanderers.iter().any(|w| w.site.is_none());
            if over && !has_temp {
                let mut placed = None;
                for _ in 0..24 {
                    let ang = self.mob_rng.f32() * std::f32::consts::TAU;
                    let dist = 12.0 + self.mob_rng.f32() * 10.0;
                    let x = (p.x + ang.cos() * dist).floor() as i32;
                    let z = (p.z + ang.sin() * dist).floor() as i32;
                    if !self.world.is_loaded(x, z) {
                        continue;
                    }
                    let col = self.world.column_info(x, z);
                    if matches!(
                        col.biome,
                        crate::world::Biome::Ocean
                            | crate::world::Biome::FrozenOcean
                            | crate::world::Biome::Beach
                            | crate::world::Biome::Swamp
                            | crate::world::Biome::VolcanicWastes
                    ) || col.height < crate::world::SEA_LEVEL + 1
                        || col.height > crate::world::WORLD_HEIGHT as i32 - 6
                    {
                        continue;
                    }
                    let h = col.height;
                    let surf = self.world.get_block(x, h, z);
                    if !is_solid(surf) || is_liquid(surf) || is_plant(surf) {
                        continue;
                    }
                    if self.world.get_block(x, h + 1, z) != AIR || self.world.get_block(x, h + 2, z) != AIR {
                        continue;
                    }
                    placed = Some((x, h + 1, z));
                    break;
                }
                if let Some((x, y, z)) = placed {
                    let seed = self.mob_rng.int(1000) as u32;
                    let kind = if self.mob_rng.f32() < 0.65 { NpcKind::Merchant } else { NpcKind::Hermit };
                    let pos = Vec3::new(x as f32 + 0.5, y as f32 + 1.02, z as f32 + 0.5);
                    self.wanderers.push(Wanderer {
                        kind,
                        pos,
                        yaw: self.player.yaw,
                        phase: 0.0,
                        timer: 120.0,
                        seed,
                        site: None,
                    });
                    let dx = x as f32 - p.x;
                    let dz = z as f32 - p.z;
                    let dir = items::compass_direction(dx, dz);
                    let dist = (dx * dx + dz * dz).sqrt();
                    let label = if kind == NpcKind::Merchant { "WANDERING MERCHANT" } else { "WANDERING HERMIT" };
                    self.toast = Some((format!("{} NEARBY: {} {:.0}m", label, dir, dist), 3.0));
                    self.audio.play(Sfx::UiOpen, None);
                    self.wander_event_cd = 240.0 + self.mob_rng.f32() * 200.0;
                }
            }
        }
    }

    /// Spawn villagers for villages the player walks up to (within 80 blocks) and despawn
    /// villages left behind (> 128 blocks). A village whose inhabitants all died stays empty for
    /// the rest of the session; re-entering the game restores it (deterministic from the seed).
    fn update_villagers_spawn(&mut self) {
        let p = self.player.pos;
        let crx = (p.x / crate::world::REGION as f32).floor() as i32;
        let crz = (p.z / crate::world::REGION as f32).floor() as i32;
        let mut plans: Vec<villagers::VillagePlan> = Vec::new();
        for rz in crz - 1..=crz + 1 {
            for rx in crx - 1..=crx + 1 {
                if self.villager_villages.contains(&(rx, rz)) {
                    continue;
                }
                if let Some(plan) = villagers::village_plan(&self.world, rx, rz) {
                    if plan.center.distance(p) < 80.0 {
                        plans.push(plan);
                    }
                }
            }
        }
        for mut plan in plans {
            for v in plan.villagers.iter_mut() {
                for (oi, st) in v.trades.iter_mut().enumerate() {
                    let (uses, demand) = self.world.trade_state(plan.key, v.index, oi as u8);
                    st.uses = uses.min(st.max_uses);
                    st.demand = demand.min(villagers::MAX_DEMAND);
                }
            }
            self.villager_villages.insert(plan.key);
            let has_golem = self
                .mobs
                .iter()
                .any(|m| m.kind == mobs::MobKind::IronGolem && m.pos.distance(plan.center) < 48.0);
            if !has_golem {
                let gx = plan.center.x.floor() as i32 + 3;
                let gz = plan.center.z.floor() as i32;
                let gy = self.world.column_info(gx, gz).height as f32 + 1.02;
                let mut g = mobs::Mob::new(mobs::MobKind::IronGolem, Vec3::new(gx as f32 + 0.5, gy, gz as f32 + 0.5));
                g.home = Vec3::new(plan.center.x, gy, plan.center.z);
                self.mobs.push(g);
            }
            self.villagers.extend(plan.villagers);
        }
        let mut gone: Vec<(i32, i32)> = Vec::new();
        self.villagers.retain(|v| {
            if v.pos.distance(p) > 128.0 {
                if !gone.contains(&v.village) {
                    gone.push(v.village);
                }
                false
            } else {
                true
            }
        });
        for k in gone {
            self.villager_villages.remove(&k);
        }
    }

    /// Build the audio environment for this frame and hand it to the engine.
    fn update_audio(&mut self, dt: f32) {
        use crate::sound::{AudioEnv, Mode};
        self.env_timer -= dt;
        if self.env_timer <= 0.0 {
            self.env_timer = 0.35;
            let p = self.player.pos;
            let (bx, by, bz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
            let roofed = !self.world.exposed_to_sky(bx, by + 2, bz);
            self.underground = self.world.dimension == Dimension::Nether || ((self.world.dimension == Dimension::Overworld) && roofed && by < 56);
            let mut water = false;
            'scan: for dy in -1..=2 {
                for dz in -4..=4 {
                    for dx in -4..=4 {
                        if is_water(self.world.get_block(bx + dx, by + dy, bz + dz)) {
                            water = true;
                            break 'scan;
                        }
                    }
                }
            }
            self.near_water = water;
        }
        let mode = if self.in_menu || self.loading.is_some() {
            Mode::Menu
        } else if self.playing {
            Mode::Playing
        } else {
            Mode::Paused
        };
        let env = AudioEnv {
            mode,
            daylight: self.world.daylight(),
            listener_pos: self.player.eye(),
            listener_right: self.player.right(),
            underground: self.underground && mode == Mode::Playing,
            near_water: self.near_water,
            in_water: self.player.in_water,
            precip: if self.world.dimension != Dimension::Overworld {
                0.0
            } else {
                self.world.precipitation_intensity()
            },
        };
        self.audio.update(&env);
    }

    /// (target, loaded, meshed) chunk counts within the render distance around the player.
    fn chunk_progress(&self) -> (usize, usize, usize) {
        let pcx = self.player.pos.x.div_euclid(16.0) as i32;
        let pcz = self.player.pos.z.div_euclid(16.0) as i32;
        let r = self.render_dist;
        let (mut target, mut loaded, mut meshed) = (0usize, 0usize, 0usize);
        for dz in -r..=r {
            for dx in -r..=r {
                if dx * dx + dz * dz > r * r + 1 {
                    continue;
                }
                target += 1;
                let key = (pcx + dx, pcz + dz);
                if let Some(ch) = self.world.chunks.get(&key) {
                    loaded += 1;
                    if !ch.dirty && self.gpu_chunks.contains_key(&key) && !self.mesh_inflight.contains(&key) {
                        meshed += 1;
                    }
                }
            }
        }
        (target, loaded, meshed)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        let max_dim = self.device.limits().max_texture_dimension_2d;
        let ww = width.min(max_dim);
        let wh = height.min(max_dim);
        let scale = self.render_scale.clamp(0.4, 1.0);
        let tw = ((ww as f32 * scale) as u32).max(64).min(max_dim);
        let th = ((wh as f32 * scale) as u32).max(64).min(max_dim);
        self.config.width = tw;
        self.config.height = th;
        self.size = (ww, wh);
        self.aspect = ww as f32 / wh as f32;
        self.surface.configure(&self.device, &self.config);
        let (depth, msaa, resolve) = create_targets(&self.device, &self.config, self.sample_count);
        self.depth_view = depth;
        self.scene_msaa_view = msaa;
        self.scene_resolve_view = resolve;
        let (bloom_a_view, bloom_b_view) = create_bloom_targets(&self.device, &self.config);
        self.bloom_a_view = bloom_a_view;
        self.bloom_b_view = bloom_b_view;
        self.scene_bind_group = make_scene_bind_group(&self.device, &self.scene_layout, &self.scene_resolve_view, &self.bloom_a_view, &self.scene_sampler);
        self.scene_plain_bg = make_bloom_bind_group(&self.device, &self.bloom_layout, &self.scene_resolve_view, &self.scene_sampler);
        self.bloom_a_bg = make_bloom_bind_group(&self.device, &self.bloom_layout, &self.bloom_a_view, &self.scene_sampler);
        self.bloom_b_bg = make_bloom_bind_group(&self.device, &self.bloom_layout, &self.bloom_b_view, &self.scene_sampler);
        self.model_depth_view = create_model_depth(&self.device, &self.config);
    }

    // ---------------- cursor / focus ----------------

    fn capture_cursor_inner(&mut self) {
        let _ = self.window.set_cursor_grab(CursorGrabMode::Locked)
            .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined));
        self.window.set_cursor_visible(false);
        self.playing = true;
        self.keys.clear();
    }

    pub fn capture_cursor(&mut self) {
        if !self.inventory_open {
            self.capture_cursor_inner();
        }
    }

    pub fn release_cursor(&mut self) {
        let _ = self.window.set_cursor_grab(CursorGrabMode::None);
        self.window.set_cursor_visible(true);
        self.playing = false;
        self.keys.clear();
        self.mouse_left = false;
        self.mouse_right = false;
    }

    pub fn pause(&mut self) {
        self.release_cursor();
        self.breaking = None;
        self.break_progress = 0.0;
    }

    pub fn on_focus(&mut self, focused: bool) {
        if self.smoke_remaining.is_some() {
            self.playing = true;
            return;
        }
        if focused {
            if self.playing && !self.inventory_open {
                self.capture_cursor_inner();
            }
        } else {
            self.pause();
        }
    }

    pub fn on_exit(&mut self) {
        self.save_game();
        self.audio.save_settings();
    }

    /// Debug helper for MCR_VISIT: find a biome or landmark and place the player in front of it.
    /// Debug helper (MCR_VISIT=cave): find a roomy underground pocket with cave decorations
    /// near spawn. Returns the feet position inside it.
    fn find_cave_view(&mut self) -> Option<(i32, i32, i32)> {
        let spawn = self.world.spawn;
        let (scx, scz) = (spawn.x.floor() as i32 >> 4, spawn.z.floor() as i32 >> 4);
        let mut fallback: Option<(i32, i32, i32)> = None;
        for r in 0..=10i32 {
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx.abs() != r && dz.abs() != r {
                        continue; // ring by ring from spawn
                    }
                    let (cx, cz) = (scx + dx, scz + dz);
                    let (x0, z0) = (cx * 16, cz * 16);
                    let mut loaded = false;
                    for lx in 2..14i32 {
                        for lz in 2..14i32 {
                            let (x, z) = (x0 + lx, z0 + lz);
                            let col = self.world.column_info(x, z);
                            if matches!(col.biome, crate::world::Biome::Ocean | crate::world::Biome::Beach) || col.height < crate::world::SEA_LEVEL + 12 {
                                continue;
                            }
                            let top_y = (col.height - 11).min(64);
                            if top_y <= 12 {
                                continue;
                            }
                            if !loaded {
                                self.world.ensure_chunk(cx, cz);
                                loaded = true;
                            }
                            for y in 12..top_y {
                                let air = |wx: i32, wy: i32, wz: i32| self.world.get_block(wx, wy, wz) == AIR;
                                let floor = self.world.get_block(x, y - 1, z);
                                if !is_solid(floor) || is_liquid(floor) {
                                    continue;
                                }
                                // a solid roof a few blocks up marks a real cave pocket, not a shaft
                                let roof = (4..=9).any(|up| is_solid(self.world.get_block(x, y + up, z)));
                                if !roof {
                                    continue;
                                }
                                let roomy = air(x, y, z) && air(x, y + 1, z) && air(x, y + 2, z)
                                    && air(x + 1, y, z) && air(x + 1, y + 1, z) && air(x, y, z + 1) && air(x, y + 1, z + 1);
                                if !roomy {
                                    continue;
                                }
                                let mut decor = 0;
                                for ez in -4..=4i32 {
                                    for ex in -4..=4i32 {
                                        for ey in 0..=2i32 {
                                            let b = self.world.get_block(x + ex, y + ey, z + ez);
                                            if matches!(b, STALACTITE | STALAGMITE | GLOW_MUSHROOM | CAVE_MUSHROOM | CAVE_MOSS) {
                                                decor += 1;
                                            }
                                        }
                                    }
                                }
                                if decor >= 2 {
                                    return Some((x, y, z));
                                }
                                fallback.get_or_insert((x, y, z));
                            }
                        }
                    }
                }
            }
        }
        fallback
    }

    fn visit(&mut self, what: &str) {
        let want = match what {
            "ocean" => Some(crate::world::Biome::Ocean),
            "beach" => Some(crate::world::Biome::Beach),
            "plains" => Some(crate::world::Biome::Plains),
            "forest" => Some(crate::world::Biome::Forest),
            "cherry" => Some(crate::world::Biome::CherryGrove),
            "jungle" => Some(crate::world::Biome::Jungle),
            "savanna" => Some(crate::world::Biome::Savanna),
            "desert" => Some(crate::world::Biome::Desert),
            "badlands" => Some(crate::world::Biome::Badlands),
            "snowy" => Some(crate::world::Biome::Snowy),
            "taiga" => Some(crate::world::Biome::Taiga),
            "mountains" => Some(crate::world::Biome::Mountains),
            "glacier" => Some(crate::world::Biome::Glacier),
            "crystal" => Some(crate::world::Biome::CrystalFields),
            "moor" => Some(crate::world::Biome::Moor),
            "birch" => Some(crate::world::Biome::BirchGrove),
            _ => None,
        };
        let mut target: Option<(i32, i32, i32)> = None;
        if what == "pyramid" || what == "tower" {
            let s = self.world.seed;
            'regions: for rz in -16..=16 {
                for rx in -16..=16 {
                    let hv = crate::noise::hash2(rx, rz, s.wrapping_add(6000));
                    let wx = rx * crate::world::REGION + 24 + (hv % 96) as i32;
                    let wz = rz * crate::world::REGION + 24 + ((hv >> 8) % 96) as i32;
                    let col = self.world.column_info(wx, wz);
                    let kind = (hv >> 16) % 4;
                    let ok = if what == "pyramid" {
                        col.biome == crate::world::Biome::Desert && kind < 3
                    } else {
                        matches!(col.biome, crate::world::Biome::Plains | crate::world::Biome::Savanna | crate::world::Biome::Forest | crate::world::Biome::Taiga) && kind == 0
                    };
                    if ok {
                        target = Some((wx, col.height, wz));
                        break 'regions;
                    }
                }
            }
        } else if what == "village" {
            'vregions: for rz in -16..=16 {
                for rx in -16..=16 {
                    if let Some((vx, vz, _)) = self.world.village_site(rx, rz) {
                        target = Some((vx, self.world.column_info(vx, vz).height, vz));
                        break 'vregions;
                    }
                }
            }
        } else if what == "dungeon" {
            'dregions: for rz in -16..=16 {
                for rx in -16..=16 {
                    if let Some((dx, dy, dz)) = self.world.dungeon_site(rx, rz) {
                        target = Some((dx, dy, dz));
                        break 'dregions;
                    }
                }
            }
        } else if what == "mineshaft" {
            'mregions: for rz in -16..=16 {
                for rx in -16..=16 {
                    if let Some((mx, my, mz)) = self.world.mineshaft_site(rx, rz) {
                        target = Some((mx, my, mz));
                        break 'mregions;
                    }
                }
            }
        } else if what == "cave" {
            target = self.find_cave_view();
        } else if what == "temple" {
            't: for rz in -16..=16 {
                for rx in -16..=16 {
                    if let Some((vx, vz)) = self.world.temple_site(rx, rz) {
                        target = Some((vx, self.world.column_info(vx, vz).height, vz));
                        break 't;
                    }
                }
            }
        } else if what == "igloo" {
            'i: for rz in -16..=16 {
                for rx in -16..=16 {
                    if let Some((vx, vz)) = self.world.igloo_site(rx, rz) {
                        target = Some((vx, self.world.column_info(vx, vz).height, vz));
                        break 'i;
                    }
                }
            }
        } else if what == "outpost" {
            'o: for rz in -16..=16 {
                for rx in -16..=16 {
                    if let Some((vx, vz)) = self.world.outpost_site(rx, rz) {
                        target = Some((vx, self.world.column_info(vx, vz).height, vz));
                        break 'o;
                    }
                }
            }
        } else if what == "shipwreck" {
            's: for rz in -16..=16 {
                for rx in -16..=16 {
                    if let Some((sx, sy, sz)) = self.world.shipwreck_site(rx, rz) {
                        target = Some((sx, sy, sz));
                        break 's;
                    }
                }
            }
        } else if let Some(biome) = want {
            let mut fallback: Option<(i32, i32, i32)> = None;
            'scan: for z in (-4200..=4200).step_by(20) {
                for x in (-4200..=4200).step_by(20) {
                    let col = self.world.column_info(x, z);
                    if col.biome != biome {
                        continue;
                    }
                    let good = if biome == crate::world::Biome::Ocean {
                        col.height < crate::world::SEA_LEVEL - 6
                    } else {
                        col.height > crate::world::SEA_LEVEL
                    };
                    if !good {
                        continue;
                    }
                    if fallback.is_none() {
                        fallback = Some((x, col.height, z));
                    }
                    // prefer large biome areas: all 3x3 samples around must match too
                    let mut ok = true;
                    'nb: for dz in [-12, 0, 12] {
                        for dx in [-12, 0, 12] {
                            if self.world.column_info(x + dx, z + dz).biome != biome {
                                ok = false;
                                break 'nb;
                            }
                        }
                    }
                    if ok {
                        target = Some((x, col.height, z));
                        break 'scan;
                    }
                }
            }
            if target.is_none() {
                target = fallback;
            }
        }
        let Some((tx, ty, tz)) = target else {
            log::warn!("MCR_VISIT: nothing found for {what}");
            return;
        };
        let dist = if what == "village" { 30 } else if what == "pyramid" { 20 } else if what == "tower" { 17 } else if what == "mineshaft" { 0 } else { 10 };
        let px = tx as f32 + 0.5;
        let pz = tz as f32 + 0.5 + dist as f32;
        let scenic = what != "pyramid" && what != "tower" && what != "dungeon" && what != "mineshaft";
        let py = ty as f32 + if what == "village" { 18.0 } else if scenic { 34.0 } else { 9.0 };
        // make sure the area around the target is generated (villages span several chunks)
        let span = if what == "village" { 4 } else if what == "mineshaft" { 3 } else { 2 };
        for dz in -span..=span {
            for dx in -span..=span {
                self.world.ensure_chunk((px.floor() as i32 >> 4) + dx, (pz.floor() as i32 >> 4) + dz);
            }
        }
        if what == "cave" {
            // light the pocket with a couple of torches in front of the camera (screenshot check)
            let mut placed = 0;
            for dz in -9..=-2i32 {
                for dx in [-3i32, 3] {
                    if placed >= 2 {
                        break;
                    }
                    let (gx, gz) = (tx + dx, tz + dz);
                    if self.world.get_block(gx, ty, gz) == AIR
                        && is_solid(self.world.get_block(gx, ty - 1, gz))
                        && self.world.get_block(gx, ty + 1, gz) == AIR
                    {
                        self.world.set_block(gx, ty, gz, TORCH);
                        placed += 1;
                    }
                }
            }
            // stand inside a roomy decorated cave pocket, looking along -Z
            self.player.pos = Vec3::new(tx as f32 + 0.5, ty as f32, tz as f32 + 0.5);
            self.player.yaw = 0.0;
            self.player.pitch = -0.05;
        } else if what == "dungeon" {
            // stand by the south side of the room, looking straight across the spawner
            self.player.pos = Vec3::new(tx as f32 + 0.5, ty as f32 + 1.0, tz as f32 + 2.45);
            self.player.yaw = 0.0;
            self.player.pitch = -0.38;
        } else if what == "mineshaft" {
            // stand in the hub, looking down the +X corridor
            self.player.pos = Vec3::new(tx as f32 + 1.5, ty as f32, tz as f32 + 1.5);
            self.player.yaw = -std::f32::consts::FRAC_PI_2;
            self.player.pitch = 0.0;
        } else if what == "temple" {
            self.player.pos = Vec3::new(tx as f32 + 0.5, ty as f32 + 6.0, tz as f32 + 10.5);
            self.player.yaw = 0.0;
            self.player.pitch = -0.3;
        } else if what == "igloo" {
            self.player.pos = Vec3::new(tx as f32 + 0.5, ty as f32 + 2.5, tz as f32 + 7.5);
            self.player.yaw = 0.0;
            self.player.pitch = -0.3;
        } else if what == "outpost" {
            self.player.pos = Vec3::new(tx as f32 + 0.5, ty as f32 + 10.5, tz as f32 + 14.5);
            self.player.yaw = 0.0;
            self.player.pitch = -0.1;
        } else if what == "shipwreck" {
            // hover just beside the wreck, looking down at the hull on the seabed
            self.player.pos = Vec3::new(tx as f32 + 0.5, ty as f32 + 5.5, tz as f32 + 10.0);
            self.player.yaw = 0.0;
            self.player.pitch = -0.42;
        } else {
            self.player.pos = Vec3::new(px, py, pz);
            self.player.yaw = 0.0;
            self.player.pitch = if what == "pyramid" || what == "tower" { -0.12 } else if what == "village" { -0.42 } else { -0.62 };
        }
        self.player.vel = Vec3::ZERO;
        self.player.mode = GameMode::Creative;
        self.player.flying = true;
        self.player.spawn = Vec3::new(px, py, pz);
        self.mobs.clear();
        self.visit_lock = 3.0;
    }

    /// Save synchronously (used on exit paths where the process may terminate right after).
    fn save_game(&mut self) {
        self.save_game_impl(true);
    }

    /// Periodic autosave: serialize on the main thread, write to disk on a helper thread
    /// so a slow disk never blocks a rendered frame.
    fn save_game_async(&mut self) {
        self.save_game_impl(false);
    }

    fn save_game_impl(&mut self, sync: bool) {
        if self.net_is_client() {
            return;
        }
        let save = PlayerSave::from_player(&self.player);
        let mob_saves: Vec<MobSave> = self.mobs.iter().filter(|m| m.health > 0.0).take(64).map(MobSave::from_mob).collect();
        let data = self.world.encode_save6(&save, &mob_saves, self.other_world.as_ref());
        let path = crate::world::slot_path(self.current_slot);
        log::info!(
            "world saved: slot={} file={} chunks={} meshed={} mobs={} bytes={} sync={}",
            self.current_slot + 1,
            path,
            self.world.chunks.len(),
            self.gpu_chunks.len(),
            mob_saves.len(),
            data.len(),
            sync
        );
        if sync {
            if let Err(e) = std::fs::write(&path, data) {
                log::warn!("save failed: {e}");
            }
        } else {
            std::thread::spawn(move || {
                if let Err(e) = std::fs::write(&path, data) {
                    log::warn!("async save failed: {e}");
                }
            });
        }
    }

    // ---------------- input ----------------

    pub fn on_key(&mut self, code: KeyCode, pressed: bool) {
        if pressed {
            if self.loading.is_some() {
                return;
            }
            if self.dead {
                match code {
                    KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space | KeyCode::KeyR => self.respawn_after_death(),
                    KeyCode::Escape => {
                        self.dead = false;
                        self.death_timer = 0.0;
                        self.save_and_to_menu();
                    }
                    _ => {}
                }
                return;
            }
            if code == KeyCode::KeyM {
                let muted = self.audio.toggle_mute();
                self.audio.save_settings();
                if !self.in_menu {
                    self.toast = Some((if muted { "SOUND MUTED" } else { "SOUND ON" }.into(), 1.2));
                }
                return;
            }
            if self.in_menu {
                if self.in_skin_editor {
                    if code == KeyCode::Escape {
                        self.in_skin_editor = false;
                    }
                } else if self.in_lan_menu {
                    match code {
                        KeyCode::Escape => {
                            self.in_lan_menu = false;
                            self.lan_error = None;
                        }
                        KeyCode::Enter | KeyCode::NumpadEnter => self.join_lan(),
                        KeyCode::Backspace => {
                            self.lan_addr.pop();
                        }
                        _ => {}
                    }
                } else if self.in_worlds_menu {
                    if code == KeyCode::Escape || code == KeyCode::Backspace {
                        self.in_worlds_menu = false;
                        self.worlds_delete_armed = None;
                    }
                } else if self.in_mods_menu {
                    if code == KeyCode::Escape || code == KeyCode::Backspace {
                        self.in_mods_menu = false;
                    }
                } else if self.in_settings_menu {
                    if code == KeyCode::Escape || code == KeyCode::Backspace {
                        self.in_settings_menu = false;
                    }
                } else {
                    match code {
                        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => self.enter_play(),
                        KeyCode::KeyN => self.start_new_world(),
                        KeyCode::KeyW => {
                            self.refresh_world_slots();
                            self.in_worlds_menu = true;
                            self.in_mods_menu = false;
                            self.worlds_delete_armed = None;
                        }
                        KeyCode::KeyO => {
                            self.in_mods_menu = true;
                            self.in_worlds_menu = false;
                            self.in_settings_menu = false;
                        }
                        KeyCode::KeyS => {
                            self.in_settings_menu = true;
                            self.in_worlds_menu = false;
                            self.in_mods_menu = false;
                            self.in_skin_editor = false;
                        }
                        _ => {}
                    }
                }
                return;
            }
            if self.chat_open {
                match code {
                    KeyCode::Escape => {
                        self.chat_open = false;
                        self.chat_input.clear();
                    }
                    KeyCode::Enter | KeyCode::NumpadEnter => {
                        let t = std::mem::take(&mut self.chat_input);
                        self.chat_open = false;
                        self.send_chat(t);
                    }
                    KeyCode::Backspace => {
                        self.chat_input.pop();
                    }
                    _ => {}
                }
                return;
            }
            if code == KeyCode::KeyT && self.playing && !self.inventory_open && !self.in_achievements && !self.in_skills {
                self.chat_open = true;
                self.chat_input.clear();
                return;
            }
            self.keys.insert(code);
            match code {
                KeyCode::KeyL => {
                    if self.playing && !self.inventory_open {
                        self.in_achievements = !self.in_achievements;
                        self.in_skills = false;
                        self.audio.play(Sfx::UiClick, None);
                    }
                }
                KeyCode::KeyP => {
                    if self.playing && !self.inventory_open {
                        self.in_skills = !self.in_skills;
                        self.in_achievements = false;
                        self.audio.play(Sfx::UiClick, None);
                    }
                }
                KeyCode::Escape => {
                    if self.in_skills {
                        self.in_skills = false;
                    } else if self.in_achievements {
                        self.in_achievements = false;
                    } else if self.inventory_open {
                        self.close_inventory();
                    } else if self.playing {
                        self.pause();
                        self.audio.play(Sfx::UiOpen, None);
                    } else {
                        self.capture_cursor_inner();
                    }
                }
                KeyCode::KeyE => {
                    if self.inventory_open {
                        self.close_inventory();
                    } else if self.playing {
                        let ui = match self.player.mode {
                            GameMode::Creative => InvUi::Creative,
                            GameMode::Survival => InvUi::Survival { table: false },
                        };
                        self.open_inventory(ui);
                    }
                }
                KeyCode::KeyR => {
                    if self.inventory_open {
                        self.player.inv.sort_slots();
                        self.audio.play(Sfx::UiClick, None);
                    }
                }
                KeyCode::KeyK => {
                    if self.playing && !self.inventory_open && self.shader_packs.len() > 1 {
                        self.shader_pack_idx = (self.shader_pack_idx + 1) % self.shader_packs.len();
                        let (id, name, glsl, params) = {
                            let p = &self.shader_packs[self.shader_pack_idx];
                            (p.id.clone(), p.name.clone(), p.glsl, p.params)
                        };
                        self.shader_params = params;
                        let msg = if glsl {
                            format!("SHADER PACK: {} (GLSL NOT SUPPORTED)", name)
                        } else {
                            format!("SHADER PACK: {}", name)
                        };
                        crate::shaderpacks::save_active(&self.shader_dir, &id);
                        self.toast = Some((msg, 2.0));
                        self.audio.play(Sfx::UiClick, None);
                    }
                }
                KeyCode::KeyN => {
                    if self.playing && !self.inventory_open {
                        self.toggle_mode();
                    }
                }
                KeyCode::F3 => self.debug = !self.debug,
                KeyCode::KeyF => {
                    if self.playing && !self.inventory_open {
                        self.try_toggle_fly();
                    }
                }
                KeyCode::Space => {
                    if self.playing && !self.inventory_open {
                        let now = Instant::now();
                        if let Some(prev) = self.last_space_press {
                            if now.duration_since(prev).as_millis() < 320 {
                                self.try_toggle_fly();
                                self.last_space_press = None;
                            } else {
                                self.last_space_press = Some(now);
                            }
                        } else {
                            self.last_space_press = Some(now);
                        }
                        self.jump_pressed = true;
                    }
                }
                _ => {
                    if self.playing && !self.inventory_open {
                        let digit = match code {
                            KeyCode::Digit1 => Some(0),
                            KeyCode::Digit2 => Some(1),
                            KeyCode::Digit3 => Some(2),
                            KeyCode::Digit4 => Some(3),
                            KeyCode::Digit5 => Some(4),
                            KeyCode::Digit6 => Some(5),
                            KeyCode::Digit7 => Some(6),
                            KeyCode::Digit8 => Some(7),
                            KeyCode::Digit9 => Some(8),
                            _ => None,
                        };
                        if let Some(d) = digit {
                            self.player.selected = d;
                        }
                    }
                }
            }
        } else {
            self.keys.remove(&code);
        }
    }

    pub fn on_mouse_button(&mut self, button: MouseButton, pressed: bool) {
        if self.loading.is_some() {
            return;
        }
        if self.in_menu {
            if pressed && button == MouseButton::Left {
                if self.in_skin_editor {
                    let (mx, my) = self.cursor_pos;
                    let hit = self
                        .ui_slots
                        .iter()
                        .rev()
                        .find(|(x, y, w, h, _)| mx >= *x && mx <= *x + *w && my >= *y && my <= *y + *h)
                        .map(|s| s.4);
                    if let Some(slot) = hit {
                        self.click_editor_slot(slot);
                    }
                } else if self.in_worlds_menu {
                    let (mx, my) = self.cursor_pos;
                    let hit = self
                        .ui_slots
                        .iter()
                        .rev()
                        .find(|(x, y, w, h, _)| mx >= *x && mx <= *x + *w && my >= *y && my <= *y + *h)
                        .map(|s| s.4);
                    if let Some(kind) = hit {
                        self.click_worlds_slot(kind);
                    }
                } else if self.in_mods_menu {
                    let (mx, my) = self.cursor_pos;
                    let hit = self
                        .ui_slots
                        .iter()
                        .rev()
                        .find(|(x, y, w, h, _)| mx >= *x && mx <= *x + *w && my >= *y && my <= *y + *h)
                        .map(|s| s.4);
                    if let Some(kind) = hit {
                        self.click_mods_slot(kind);
                    }
                } else if self.in_settings_menu {
                    if button == MouseButton::Left && pressed {
                        if let Some(ch) = self.slider_at(self.cursor_pos.0, self.cursor_pos.1) {
                            self.sound_drag = Some(ch);
                            self.apply_sound_drag(self.cursor_pos.0, ch);
                        } else {
                            let (mx, my) = self.cursor_pos;
                            let hit = self
                                .ui_slots
                                .iter()
                                .rev()
                                .find(|(x, y, w, h, _)| mx >= *x && mx <= *x + *w && my >= *y && my <= *y + *h)
                                .map(|s| s.4);
                            if let Some(kind) = hit {
                                self.click_settings_slot(kind);
                            }
                        }
                    } else if button == MouseButton::Left {
                        self.sound_drag = None;
                    }
                } else if let Some(action) = self.menu_hover {
                    self.activate_ui(action);
                }
            }
            return;
        }
        if self.in_skills && !self.inventory_open {
            if pressed && button == MouseButton::Left {
                let (mx, my) = self.cursor_pos;
                let hit = self
                    .ui_slots
                    .iter()
                    .rev()
                    .find(|(x, y, w, h, _)| mx >= *x && mx <= *x + *w && my >= *y && my <= *y + *h)
                    .map(|s| s.4);
                if let Some(slot) = hit {
                    self.click_ui_slot(slot, false);
                }
            }
            return;
        }
        if self.inventory_open {
            let is_item_btn = button == MouseButton::Left || button == MouseButton::Right;
            if pressed && is_item_btn {
                let (mx, my) = self.cursor_pos;
                let hit = self
                    .ui_slots
                    .iter()
                    .rev()
                    .find(|(x, y, w, h, _)| mx >= *x && mx <= *x + *w && my >= *y && my <= *y + *h)
                    .map(|s| s.4);
                if let Some(slot) = hit {
                    let shift = self.keys.contains(&KeyCode::ShiftLeft) || self.keys.contains(&KeyCode::ShiftRight);
                    if drag_slot_allowed(slot, self.inv_ui) && !shift {
                        self.drag = Some(DragState {
                            right: button == MouseButton::Right,
                            start: slot,
                            slots: vec![slot],
                            moved: false,
                        });
                    } else {
                        self.click_ui_slot(slot, button == MouseButton::Right);
                    }
                }
            } else if !pressed && is_item_btn {
                if let Some(d) = self.drag.as_ref() {
                    if d.right == (button == MouseButton::Right) {
                        self.finish_drag();
                    }
                }
            }
            return;
        }
        if !self.playing {
            // pause menu: buttons and sound sliders are clickable/draggable
            if button == MouseButton::Left {
                if pressed {
                    if let Some(ch) = self.slider_at(self.cursor_pos.0, self.cursor_pos.1) {
                        self.sound_drag = Some(ch);
                        self.apply_sound_drag(self.cursor_pos.0, ch);
                    } else {
                        let (mx, my) = self.cursor_pos;
                        let hit = self
                            .ui_slots
                            .iter()
                            .rev()
                            .find(|(x, y, w, h, _)| mx >= *x && mx <= *x + *w && my >= *y && my <= *y + *h)
                            .map(|s| s.4);
                        if let Some(kind) = hit {
                            self.click_pause_slot(kind);
                        } else if let Some(action) = self.menu_hover {
                            self.activate_ui(action);
                        }
                    }
                } else if self.sound_drag.take().is_some() {
                    self.audio.save_settings();
                }
            }
            return;
        }
        match button {
            MouseButton::Left => self.mouse_left = pressed,
            MouseButton::Right => {
                self.mouse_right = pressed;
                if pressed {
                    self.right_click_pressed = true;
                }
            }
            MouseButton::Middle => {
                if pressed && self.player.mode == GameMode::Creative {
                    let hit = self.world.raycast(self.player.eye(), self.player.forward(), PLAYER_REACH);
                    if let Some(hit) = hit {
                        if items::block_of_item(hit.id as u16).is_some() {
                            self.player.set_held(Some(ItemStack::new(hit.id as u16, 64)));
                            self.toast = Some((format!("PICKED {}", def(hit.id).name), 1.2));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub fn on_scroll(&mut self, dy: f32) {
        if self.inventory_open {
            if self.inv_ui == InvUi::Creative && dy != 0.0 {
                let step = 3usize;
                if dy < 0.0 {
                    self.creative_scroll = self.creative_scroll.saturating_add(step);
                } else {
                    self.creative_scroll = self.creative_scroll.saturating_sub(step);
                }
            }
            return;
        }
        if !self.playing || dy == 0.0 {
            return;
        }
        let sel = self.player.selected as i32;
        let next = (sel + if dy < 0.0 { 1 } else { -1 }).rem_euclid(9);
        self.player.selected = next as usize;
    }

    pub fn on_mouse_motion(&mut self, dx: f32, dy: f32) {
        if self.visit_lock > 0.0 {
            return;
        }
        if self.playing && !self.inventory_open {
            self.player.look(dx, dy, 0.0022);
        }
    }

    pub fn on_cursor_moved(&mut self, x: f32, y: f32) {
        // winit reports cursor positions in physical pixels, same units as our UI layout
        self.cursor_pos = (x, y);
        if let Some(ch) = self.sound_drag {
            self.apply_sound_drag(x, ch);
        }
        if self.inventory_open && self.drag.is_some() {
            let ui = self.inv_ui;
            let hit = self
                .ui_slots
                .iter()
                .rev()
                .find(|(sx, sy, sw, sh, _)| x >= *sx && x <= *sx + *sw && y >= *sy && y <= *sy + *sh)
                .map(|s| s.4);
            if let Some(slot) = hit {
                if let Some(d) = self.drag.as_mut() {
                    if drag_slot_allowed(slot, ui) && !d.slots.contains(&slot) {
                        d.slots.push(slot);
                        if slot != d.start {
                            d.moved = true;
                        }
                    }
                }
            }
        }
    }

    // ---------------- per-frame update ----------------

    pub fn frame(&mut self, dt: f32) {
        let frame_start = Instant::now();
        // frame-time statistics (last ~2 s at 60 Hz) for the F3 overlay and smoke tests
        let cur_ms = dt * 1000.0;
        self.frame_ms_hist.push_back(cur_ms);
        if self.frame_ms_hist.len() > 120 {
            self.frame_ms_hist.pop_front();
        }
        let mut sum = 0.0f32;
        let mut mx = 0.0f32;
        for &v in &self.frame_ms_hist {
            sum += v;
            if v > mx {
                mx = v;
            }
        }
        self.frame_ms_avg = sum / self.frame_ms_hist.len().max(1) as f32;
        self.frame_ms_max = mx;
        if self.smoke_remaining.is_some() {
            self.smoke_frames += 1;
            self.smoke_total_ms += cur_ms;
            if cur_ms > self.smoke_max_ms {
                self.smoke_max_ms = cur_ms;
            }
            if cur_ms > 20.0 {
                self.smoke_slow_frames += 1;
            }
            let b = if cur_ms < 14.0 { 0 } else if cur_ms < 18.0 { 1 } else if cur_ms < 22.0 { 2 } else if cur_ms < 30.0 { 3 } else if cur_ms < 50.0 { 4 } else { 5 };
            self.smoke_buckets[b] += 1;
            self.smoke_wait_ms += self.last_wait_ms;
            let work = (cur_ms - self.last_wait_ms).max(0.0);
            if work > self.smoke_work_max_ms {
                self.smoke_work_max_ms = work;
            }
        }
        if let Some(rem) = &mut self.smoke_remaining {
            self.playing = true;
            *rem -= dt;
            // MCR_SMOKE_HOP: teleport 96 blocks every 0.8 s to stress chunk streaming
            if self.smoke_hop {
                self.smoke_hop_t += dt;
                if self.smoke_hop_t >= 0.8 {
                    self.smoke_hop_t = 0.0;
                    self.player.mode = GameMode::Creative;
                    self.player.flying = true;
                    self.player.pos.x += 96.0;
                    self.player.vel = Vec3::ZERO;
                    self.fade = 0.0;
                }
            }
            if *rem <= 0.0 {
                self.save_game();
                let n = self.smoke_frames.max(1) as f32;
                let avg = self.smoke_total_ms / n;
                log::info!(
                    "smoke test finished: frames={} avg={:.2}ms max={:.2}ms slow(>20ms)={} wait_avg={:.2}ms work_avg={:.2}ms work_max={:.2}ms buckets[<14,<18,<22,<30,<50,>=50]={:?} sim_step_jitter_avg={:.3}ms max={:.3}ms",
                    self.smoke_frames,
                    avg,
                    self.smoke_max_ms,
                    self.smoke_slow_frames,
                    self.smoke_wait_ms / n,
                    avg - self.smoke_wait_ms / n,
                    self.smoke_work_max_ms,
                    self.smoke_buckets,
                    self.smoke_sim_dev_sum / n,
                    self.smoke_sim_dev_max
                );
                let pn = self.prof_n.max(1) as f32;
                log::info!(
                    "PROF acquire={:.2}ms encode={:.2}ms submit={:.2}ms present={:.2}ms draws/frame={} indices/frame={}",
                    self.prof_tex / pn,
                    self.prof_enc / pn,
                    self.prof_sub / pn,
                    self.prof_pres / pn,
                    self.prof_draws / self.prof_n.max(1),
                    self.prof_indices / self.prof_n.max(1)
                );
                std::process::exit(0);
            }
        }
        // Simulation step: the vsync/present cadence on the CPU side is bursty (e.g. 6/6/36 ms
        // frames that the display still shows evenly), so gameplay advances by the mean frame
        // time over the last ~30 frames instead of the raw delta. Clamped so stalls never teleport.
        let raw_dt = dt.clamp(0.001, 0.1);
        let real_dt = dt.max(0.00005);
        self.sim_hist.push_back(raw_dt);
        if self.sim_hist.len() > 30 {
            self.sim_hist.pop_front();
        }
        let mean_dt = self.sim_hist.iter().sum::<f32>() / self.sim_hist.len() as f32;
        let sim_dt = mean_dt.clamp(self.frame_period * 0.5, self.frame_period * 2.5).min(0.05);
        if self.smoke_remaining.is_some() {
            let dev = (sim_dt - self.last_sim_dt).abs() * 1000.0;
            self.smoke_sim_dev_sum += dev;
            if dev > self.smoke_sim_dev_max {
                self.smoke_sim_dev_max = dev;
            }
        }
        self.last_sim_dt = sim_dt;
        let _ = mean_dt;
        let dt = sim_dt;
        self.tick += dt;
        self.visit_lock = (self.visit_lock - dt).max(0.0);
        self.fps_timer += real_dt;
        self.fps_frames += 1;
        if self.fps_timer >= 0.5 {
            self.fps = self.fps_frames as f32 / self.fps_timer;
            self.fps_timer = 0.0;
            self.fps_frames = 0;
            let s = *self.audio.settings();
            if s.auto_perf && s.preset > 0 && self.fps > 1.0 && self.fps < 24.0 && self.loading.is_none() && !self.in_menu && self.playing {
                self.low_fps_streak += 1;
                if self.low_fps_streak >= 2 && self.auto_perf_cooldown <= 0.0 {
                    let p = s.preset - 1;
                    self.apply_graphics_preset(p);
                    self.auto_perf_cooldown = 6.0;
                    self.low_fps_streak = 0;
                    self.toast = Some((format!("AUTO PERF: {}", self.audio.settings().preset_name()), 2.0));
                }
            } else {
                self.low_fps_streak = 0;
            }
        }
        self.auto_perf_cooldown = (self.auto_perf_cooldown - dt).max(0.0);
        self.place_cooldown = (self.place_cooldown - dt).max(0.0);
        if let Some((_, t)) = &mut self.toast {
            *t -= dt;
            if *t <= 0.0 {
                self.toast = None;
            }
        }

        self.fade = (self.fade - dt * 1.8).max(0.0);
        if self.loading.is_some() {
            self.loading.as_mut().unwrap().timer += dt;
            self.update_chunks(dt);
            let (target, loaded, meshed) = self.chunk_progress();
            let ready = loaded >= target && meshed >= target;
            let timer = self.loading.as_ref().unwrap().timer;
            let to_game = self.loading.as_ref().unwrap().to_game;
            if ready && timer >= 0.9 {
                self.loading = None;
                if to_game {
                    self.enter_play();
                } else {
                    self.release_cursor();
                    self.in_menu = true;
                }
            }
        } else if self.playing && !self.inventory_open {
            self.world.time = (self.world.time + dt as f64).rem_euclid(DAY_LENGTH);
            let input = self.build_input();
            let sprinting = input.sprint;
            let prev_pos = self.player.pos;
            let prev_health = self.player.health;
            let prev_on_ground = self.player.on_ground;
            let prev_in_water = self.player.in_water;
            let prev_vel_y = self.player.vel.y;
            if self.riding_cart.is_some() {
                self.update_minecart(dt, input);
            } else if self.riding_boat.is_some() {
                self.update_boat(dt, input);
            } else if self.riding_horse.is_some() {
                self.update_riding_horse(dt, input);
            } else {
                if self.parachute_timer > 0.0 && !self.player.on_ground && !self.player.flying {
                    self.player.vel.y = self.player.vel.y.max(-2.4);
                    self.player.fall_distance = 0.0;
                }
                let Renderer { world, player, .. } = self;
                player.update(dt, world, input);
            }
            self.jump_pressed = false;
            let mut death_cued = false;
            // survival death: drop the inventory where the player fell and show the death screen
            if self.player.health <= 0.0 && self.player.mode == GameMode::Survival && !self.dead {
                self.audio.play(Sfx::PlayerDeath, None);
                death_cued = true;
                self.drop_inventory_on_death();
                self.dead = true;
                self.death_timer = 0.0;
                self.toast = None;
                self.breaking = None;
                self.break_progress = 0.0;
                self.mouse_left = false;
                self.mouse_right = false;
                self.release_cursor();
            }
            self.attack_cooldown = (self.attack_cooldown - dt).max(0.0);
            self.hand_swing = (self.hand_swing - dt * 4.0).max(0.0);
            self.hand_equip = (self.hand_equip - dt * 4.5).max(0.0);
            let held_key = (self.player.selected, self.player.held().map(|s| s.id).unwrap_or(0));
            if self.hand_last != Some(held_key) {
                let had_one = self.hand_last.is_some();
                self.hand_last = Some(held_key);
                if had_one {
                    self.hand_equip = 1.0;
                }
            }
            self.spell_cooldown = (self.spell_cooldown - dt).max(0.0);
            self.grapple_cd = (self.grapple_cd - dt).max(0.0);
            self.parachute_timer = (self.parachute_timer - dt).max(0.0);
            self.grapple_line = match self.grapple_line {
                Some((a, b, t)) => {
                    let nt = t - dt;
                    if nt > 0.0 { Some((a, b, nt)) } else { None }
                }
                None => None,
            };
            self.player.mana = (self.player.mana + dt * 8.0).min(crate::magic::MANA_MAX);
            if !self.in_achievements
                && !self.in_skills
                && self.riding_cart.is_none()
                && self.riding_boat.is_none()
                && self.riding_horse.is_none()
            {
                self.update_interaction(dt);
            }
            // ---- lava contact & burning for the player ----
            let ppos = self.player.pos;
            let eye_p = self.player.eye();
            let player_in_lava = is_lava(self.world.get_block(ppos.x.floor() as i32, ppos.y.floor() as i32, ppos.z.floor() as i32))
                || is_lava(self.world.get_block(eye_p.x.floor() as i32, eye_p.y.floor() as i32, eye_p.z.floor() as i32));
            self.player_lava_hit = (self.player_lava_hit - dt).max(0.0);
            if player_in_lava {
                if self.player_lava_hit <= 0.0 {
                    self.player_lava_hit = 0.5;
                    self.player.damage(4.0);
                    self.audio.play(Sfx::LavaSizzle, Some(ppos));
                }
                self.player_burn = 4.0;
            }
            let player_in_fire = self.world.get_block(ppos.x.floor() as i32, ppos.y.floor() as i32, ppos.z.floor() as i32) == FIRE
                || self.world.get_block(eye_p.x.floor() as i32, eye_p.y.floor() as i32, eye_p.z.floor() as i32) == FIRE;
            if player_in_fire {
                if self.player_lava_hit <= 0.0 {
                    self.player_lava_hit = 0.5;
                    self.player.damage(1.5);
                }
                self.player_burn = self.player_burn.max(3.0);
            }
            if self.player_burn > 0.0 {
                self.player_burn = (self.player_burn - dt).max(0.0);
                self.player_burn_tick -= dt;
                if self.player_burn_tick <= 0.0 {
                    self.player_burn_tick = 0.8;
                    self.player.damage(1.0);
                }
            } else {
                self.player_burn_tick = 0.0;
            }
            // ---- portal travel: standing in the portal field for 3 s ----
            self.portal_cooldown = (self.portal_cooldown - dt).max(0.0);
            let feet_q = self.player.pos;
            let eye_q = self.player.eye();
            let feet_block = self.world.get_block(feet_q.x.floor() as i32, feet_q.y.floor() as i32, feet_q.z.floor() as i32);
            let eye_block = self.world.get_block(eye_q.x.floor() as i32, eye_q.y.floor() as i32, eye_q.z.floor() as i32);
            let in_portal = matches!(feet_block, NETHER_PORTAL | END_PORTAL | AETHER_PORTAL)
                || matches!(eye_block, NETHER_PORTAL | END_PORTAL | AETHER_PORTAL);
            if in_portal && self.portal_cooldown <= 0.0 {
                self.portal_timer += dt;
                if self.portal_timer >= 3.0 {
                    self.teleport_dimension();
                }
            } else if !in_portal {
                self.portal_timer = (self.portal_timer - dt * 2.0).max(0.0);
            }
            // ---- movement, landing, water cues ----
            let dx = self.player.pos.x - prev_pos.x;
            let dz = self.player.pos.z - prev_pos.z;
            let moved_h = (dx * dx + dz * dz).sqrt();
            let feet_pos = self.player.pos;
            if !prev_in_water && self.player.in_water {
                self.audio.play(Sfx::Splash, Some(feet_pos));
            }
            if !prev_on_ground && self.player.on_ground && !self.player.flying && prev_vel_y < -6.0 {
                self.audio.play(Sfx::Land, Some(feet_pos));
            }
            if self.player.on_ground && !self.player.flying && !self.player.in_water {
                self.foot_accum += moved_h;
                let stride = if sprinting { 1.35 } else { 1.75 };
                if self.foot_accum >= stride {
                    self.foot_accum = 0.0;
                    let bx = feet_pos.x.floor() as i32;
                    let by = (feet_pos.y - 0.2).floor() as i32;
                    let bz = feet_pos.z.floor() as i32;
                    let under = self.world.get_block(bx, by, bz);
                    if under != AIR && !is_liquid(under) {
                        self.audio.play(
                            Sfx::Footstep(under),
                            Some(Vec3::new(bx as f32 + 0.5, by as f32 + 1.0, bz as f32 + 0.5)),
                        );
                    }
                }
                self.swim_accum = 0.0;
            } else if self.player.in_water {
                self.foot_accum = 0.0;
                self.swim_accum += dt;
                if moved_h > 0.25 && self.swim_accum >= 0.85 {
                    self.swim_accum = 0.0;
                    self.audio.play(Sfx::Swim, Some(feet_pos));
                }
            } else {
                self.foot_accum = 0.0;
                self.swim_accum = 0.0;
            }
            let tick = if self.net_is_client() {
                mobs::MobTick::default()
            } else {
                let Renderer { world, player, mobs, arrows, mob_rng, .. } = self;
                mobs::update_mobs(world, mobs, player, arrows, dt, mob_rng)
            };
            let arrow_cues = mobs::update_arrows(&self.world, &mut self.arrows, &mut self.player, dt);
            // player arrows damage mobs and villagers instead of the player
            let mut ai = 0;
            while ai < self.arrows.len() {
                if !self.arrows[ai].friendly {
                    ai += 1;
                    continue;
                }
                let ap = self.arrows[ai].pos;
                let admg = self.arrows[ai].damage;
                let mut hit = false;
                let mut hit_village: Option<(i32, i32)> = None;
                for m in self.mobs.iter_mut() {
                    if m.health <= 0.0 {
                        continue;
                    }
                    let hw = m.kind.half_width() + 0.22;
                    let h = m.kind.height() + 0.1;
                    if ap.x > m.pos.x - hw
                        && ap.x < m.pos.x + hw
                        && ap.z > m.pos.z - hw
                        && ap.z < m.pos.z + hw
                        && ap.y > m.pos.y
                        && ap.y < m.pos.y + h
                    {
                        m.health -= admg;
                        m.hurt_timer = 0.35;
                        m.flee_timer = 6.0;
                        hit = true;
                        break;
                    }
                }
                if !hit {
                    for v in self.villagers.iter_mut() {
                        if v.health <= 0.0 {
                            continue;
                        }
                        let hw = 0.46;
                        if ap.x > v.pos.x - hw
                            && ap.x < v.pos.x + hw
                            && ap.z > v.pos.z - hw
                            && ap.z < v.pos.z + hw
                            && ap.y > v.pos.y
                            && ap.y < v.pos.y + 1.95
                        {
                            hit_village = Some(v.village);
                            v.hurt(admg, self.player.pos);
                            hit = true;
                            break;
                        }
                    }
                }
                if let Some(vil) = hit_village {
                    self.world.add_reputation(vil, villagers::REP_HIT_LOSS);
                }
                if hit {
                    self.audio.play(Sfx::ArrowHit, Some(ap));
                    self.arrows.remove(ai);
                } else {
                    ai += 1;
                }
            }
            let villager_ev = {
                let Renderer { world, villagers, mobs, player, mob_rng, .. } = self;
                villagers::update_villagers(world, villagers, mobs, player, dt, mob_rng)
            };
            for p in &villager_ev.hurt {
                self.audio.play(Sfx::VillagerHurt, Some(*p));
            }
            for p in &villager_ev.killed {
                self.audio.play(Sfx::VillagerDeath, Some(*p));
            }
            for p in &villager_ev.ambient {
                self.audio.play(Sfx::VillagerAmbient, Some(*p));
            }
            // ---- lava contact & burning for mobs and villagers ----
            let mut sizzle: Option<Vec3> = None;
            {
                let Renderer { world, mobs, villagers, .. } = self;
                let in_lava_at = |world: &World, pos: Vec3| -> bool {
                    let bx = pos.x.floor() as i32;
                    let by = pos.y.floor() as i32;
                    let bz = pos.z.floor() as i32;
                    is_lava(world.get_block(bx, by, bz)) || is_lava(world.get_block(bx, by + 1, bz))
                };
                let in_fire_at = |world: &World, pos: Vec3| -> bool {
                    let bx = pos.x.floor() as i32;
                    let by = pos.y.floor() as i32;
                    let bz = pos.z.floor() as i32;
                    world.get_block(bx, by, bz) == FIRE || world.get_block(bx, by + 1, bz) == FIRE
                };
                for m in mobs.iter_mut() {
                    if m.health <= 0.0 {
                        continue;
                    }
                    if in_lava_at(world, m.pos) {
                        m.health -= 6.0 * dt;
                        m.burning = 4.0;
                        m.hurt_timer = m.hurt_timer.max(0.15);
                        if sizzle.is_none() {
                            sizzle = Some(m.pos);
                        }
                    } else if in_fire_at(world, m.pos) {
                        m.health -= 3.0 * dt;
                        m.burning = m.burning.max(3.0);
                        m.hurt_timer = m.hurt_timer.max(0.15);
                    }
                    if m.tick_burn(dt) {
                        m.health -= 1.0;
                    }
                }
                for v in villagers.iter_mut() {
                    if v.health <= 0.0 {
                        continue;
                    }
                    if in_lava_at(world, v.pos) {
                        v.health -= 6.0 * dt;
                        v.burning = 4.0;
                        v.hurt_timer = v.hurt_timer.max(0.15);
                        if sizzle.is_none() {
                            sizzle = Some(v.pos);
                        }
                    } else if in_fire_at(world, v.pos) {
                        v.health -= 3.0 * dt;
                        v.burning = v.burning.max(3.0);
                        v.hurt_timer = v.hurt_timer.max(0.15);
                    }
                    if v.tick_burn(dt) {
                        v.health -= 1.0;
                    }
                }
            }
            if let Some(p) = sizzle {
                self.audio.play(Sfx::LavaSizzle, Some(p));
            }
            for pos in &tick.blasts {
                self.audio.play(Sfx::Explosion, Some(*pos));
            }
            for pos in &tick.arrow_shots {
                self.audio.play(Sfx::BowShoot, Some(*pos));
            }
            for pos in &tick.hisses {
                self.audio.play(Sfx::CreeperHiss, Some(*pos));
            }
            for cue in &arrow_cues {
                self.audio.play(Sfx::ArrowHit, Some(cue.pos));
            }
            for &(kind, pos) in &tick.killed {
                self.audio.play(Sfx::MobDeath(kind), Some(pos));
                self.add_xp(items::mob_xp(kind));
                if kind == mobs::MobKind::EnderDragon {
                    self.world.end_dragon_defeated = true;
                    self.ach("dragon");
                    self.toast = Some(("ENDER DRAGON DEFEATED!".into(), 3.0));
                } else if kind.hostile() {
                    self.ach("monster_hunter");
                    if kind == mobs::MobKind::CrystalWarden {
                        self.ach("crystal_warden");
                        self.toast = Some(("CRYSTAL WARDEN DEFEATED!".into(), 2.8));
                    } else if kind == mobs::MobKind::FrostTitan {
                        self.ach("frost_titan");
                        self.toast = Some(("FROST TITAN DEFEATED!".into(), 2.8));
                    } else if kind == mobs::MobKind::SkyWarden {
                        self.ach("sky_warden");
                        self.toast = Some(("SKY WARDEN DEFEATED!".into(), 2.8));
                    } else if kind == mobs::MobKind::Lich {
                        self.ach("lich");
                        self.toast = Some(("ANCIENT LICH DEFEATED!".into(), 2.8));
                    } else if kind == mobs::MobKind::ArenaChampion {
                        self.ach("champion");
                        self.toast = Some(("ARENA CHAMPION DEFEATED!".into(), 2.8));
                    }
                }
                // hunt contract progress
                let mut quest_msg: Option<String> = None;
                if let Some(q) = self.world.active_quest.as_mut() {
                    if q.kind == crate::quests::QuestKind::Hunt && q.target == kind.index() as u16 && q.progress < q.need {
                        q.progress += 1;
                        quest_msg = Some(if q.progress >= q.need {
                            "CONTRACT READY TO CLAIM".into()
                        } else {
                            format!("CONTRACT PROGRESS {}/{}", q.progress, q.need)
                        });
                    }
                }
                if let Some(m) = quest_msg {
                    self.toast = Some((m, 1.8));
                }
                if kind == mobs::MobKind::Creeper {
                    // the creeper died in its own blast: a burst of dust instead of loot
                    self.spawn_particles_at(pos + Vec3::new(0.0, 0.7, 0.0), atlas::t::STONE, 30);
                    continue;
                }
                let looting = self.player.held().map_or(0, |s| items::ench_level(&s, items::ENCH_LOOTING));
                let loot = items::mob_loot(kind, &mut self.mob_rng);
                let drop_pos = pos + Vec3::new(0.0, 0.7, 0.0);
                for mut st in loot {
                    if looting > 0 {
                        let max = items::item_props(st.id).max_stack;
                        if max > 1 {
                            st.count = (st.count as u16 + looting as u16).min(max as u16) as u8;
                        }
                    }
                    self.scatter_item(drop_pos, st);
                }
            }
            // random ambient mob voices nearby
            self.mob_ambient_timer -= dt;
            if self.mob_ambient_timer <= 0.0 {
                self.mob_ambient_timer = 4.0 + self.mob_rng.f32() * 4.0;
                let pp = self.player.pos;
                let candidates: Vec<(mobs::MobKind, Vec3)> = self
                    .mobs
                    .iter()
                    .filter(|m| m.pos.distance(pp) < 20.0 && m.kind != mobs::MobKind::Creeper)
                    .map(|m| (m.kind, m.pos + Vec3::new(0.0, m.kind.height() * 0.6, 0.0)))
                    .collect();
                if !candidates.is_empty() {
                    let i = ((self.mob_rng.f32() * candidates.len() as f32) as usize) % candidates.len();
                    let (k, p) = candidates[i];
                    self.audio.play(Sfx::MobAmbient(k), Some(p));
                }
            }
            if !death_cued && self.player.health < prev_health - 0.001 {
                self.audio.play(Sfx::PlayerHurt, None);
            }
            self.update_wanderers(dt);
            if self.world.dimension == Dimension::Overworld {
                self.villager_timer -= dt;
                if self.villager_timer <= 0.0 {
                    self.villager_timer = 0.5;
                    self.update_villagers_spawn();
                }
                self.spawn_timer += dt;
                if self.spawn_timer > 2.5 && self.mobs.len() < 14 && !self.net_is_client() {
                    self.spawn_timer = 0.0;
                    let Renderer { world, mobs, mob_rng, player, .. } = self;
                    mobs::try_spawn(world, mobs, player.pos, mob_rng, false);
                }
                self.spawner_timer += dt;
                if self.spawner_timer > 3.2 && !self.net_is_client() {
                    self.spawner_timer = 0.0;
                    self.tick_spawners();
                }
                self.cave_spawn_timer += dt;
                if self.cave_spawn_timer > 2.2 && !self.net_is_client() {
                    self.cave_spawn_timer = 0.0;
                    let Renderer { world, mobs, mob_rng, player, .. } = self;
                    mobs::try_spawn_cave(world, mobs, player.pos, mob_rng);
                }
                // nightly raid on the nearest loaded village: up to 3 waves of raiders
                let day = (self.world.time / DAY_LENGTH) as i64;
                let night = self.world.daylight() < 0.25;
                if !self.net_is_client() && night && day != self.raid_day {
                    self.raid_day = day;
                    if let Some(center) = self.villagers.first().map(|v| v.center) {
                        self.raid_wave = 1;
                        self.raid_timer = 0.0;
                        self.raid_center = Some(center);
                        self.spawn_raid_wave(center, 1);
                        self.toast = Some(("RAID WAVE 1 ON THE VILLAGE!".into(), 2.6));
                    }
                }
                if !self.net_is_client() {
                if let Some(center) = self.raid_center {
                    if self.raid_wave > 0 && self.raid_wave < 3 {
                        let raiders = self.mobs.iter().filter(|m| m.kind == mobs::MobKind::Raider && m.health > 0.0).count();
                        if raiders == 0 {
                            self.raid_timer += dt;
                            if self.raid_timer > 18.0 {
                                self.raid_timer = 0.0;
                                self.raid_wave += 1;
                                self.spawn_raid_wave(center, self.raid_wave);
                                self.toast = Some((format!("RAID WAVE {} ON THE VILLAGE!", self.raid_wave), 2.6));
                            }
                        } else {
                            self.raid_timer = 0.0;
                        }
                    } else if self.raid_wave >= 3 && !self.mobs.iter().any(|m| m.kind == mobs::MobKind::Raider && m.health > 0.0) {
                        self.raid_center = None;
                        self.raid_wave = 0;
                    }
                }
                }
                if !self.net_is_client() {
                    self.update_events(dt);
                }
            } else {
                self.spawn_timer += dt;
                if self.world.dimension == Dimension::Nether {
                    // nether: zombie piglins and wither skeletons on nether ground
                    if self.spawn_timer > 2.8 && self.mobs.len() < 12 && !self.net_is_client() {
                        self.spawn_timer = 0.0;
                        let Renderer { world, mobs, mob_rng, player, .. } = self;
                        mobs::try_spawn_nether(world, mobs, player.pos, mob_rng);
                    }
                } else if self.world.dimension == Dimension::End
                    && self.spawn_timer > 3.0
                    && self.mobs.len() < 12
                    && !self.net_is_client()
                {
                    // end: endermen on end stone
                    self.spawn_timer = 0.0;
                    let Renderer { world, mobs, mob_rng, player, .. } = self;
                    mobs::try_spawn_end(world, mobs, player.pos, mob_rng);
                }
            }
            // pressure plates follow entity feet cells (throttled to ~12 Hz); repeaters run their delayed timers
            self.plate_timer += dt;
            if self.plate_timer >= 0.08 {
                self.plate_timer = 0.0;
                let mut occupied: Vec<(i32, i32, i32)> = Vec::with_capacity(4 + self.mobs.len() + self.villagers.len());
                occupied.push((self.player.pos.x.floor() as i32, self.player.pos.y.floor() as i32, self.player.pos.z.floor() as i32));
                for m in &self.mobs {
                    occupied.push((m.pos.x.floor() as i32, m.pos.y.floor() as i32, m.pos.z.floor() as i32));
                }
                for v in &self.villagers {
                    occupied.push((v.pos.x.floor() as i32, v.pos.y.floor() as i32, v.pos.z.floor() as i32));
                }
                self.world.update_pressure_plates(&occupied);
            }
            self.world.tick_observers(dt);
            if !self.net_is_client() {
                let crop_changes = self.world.tick_crops(dt);
                for ((cx, cy, cz), cid) in crop_changes {
                    self.net_block_changed(cx, cy, cz, cid);
                    let dx = cx as f32 + 0.5 - self.player.pos.x;
                    let dz = cz as f32 + 0.5 - self.player.pos.z;
                    if dx * dx + dz * dz < 24.0 * 24.0 && self.mob_rng.f32() < 0.5 {
                        self.spawn_particles_at(Vec3::new(cx as f32 + 0.5, cy as f32 + 0.3, cz as f32 + 0.5), def(cid).top, 3);
                    }
                }
            }
            self.update_trial(dt);
            self.tick_automation(dt);
            let tnt_blasts = self.world.tick_tnt(dt);
            for bp in tnt_blasts {
                self.apply_tnt_blast(bp);
            }
            self.world.tick_redstone(dt);
            self.world.resolve_redstone_if_dirty();
            self.tick_redstone_devices(dt);
            self.world.tick_water(dt);
            let quenched = self.world.tick_lava(dt);
            if let Some(&p) = quenched.first() {
                self.audio.play(Sfx::LavaSizzle, Some(Vec3::new(p.0 as f32 + 0.5, p.1 as f32 + 0.5, p.2 as f32 + 0.5)));
            }
            let fire_events = self.world.tick_fire(dt);
            for p in &fire_events {
                let c = Vec3::new(p.0 as f32 + 0.5, p.1 as f32 + 0.5, p.2 as f32 + 0.5);
                if c.distance(self.player.pos) < 18.0 {
                    self.audio.play(Sfx::FireCrackle, Some(c));
                    break;
                }
            }
            // ---- seasons: toast + achievements when the Overworld season turns ----
            if self.world.dimension == Dimension::Overworld {
                let cur = self.world.season_index();
                if cur != self.last_season {
                    self.last_season = cur;
                    let s = self.world.season();
                    self.toast = Some((format!("{} HAS BEGUN", s.name()), 2.4));
                    self.audio.play(Sfx::UiOpen, None);
                    self.ach("season");
                }
                if self.world.year_count() >= 1 {
                    self.ach("year");
                }
            }
            // ---- weather: rain/snow particles and thunderstorms ----
            let precip_now = if self.world.dimension != Dimension::Overworld {
                0.0
            } else {
                self.world.precipitation_intensity()
            };
            self.lightning_flash = (self.lightning_flash - dt * 3.5).max(0.0);
            if precip_now > 0.05 {
                let px = self.player.pos.x.floor() as i32;
                let pz = self.player.pos.z.floor() as i32;
                let kind = self.world.precip_at(px, pz);
                if kind != crate::world::Precip::None {
                    let wnow = self.world.weather();
                    let density = if wnow == crate::world::Weather::Blizzard { 420.0 } else { 260.0 };
                    let want = ((precip_now * dt * density) as usize
                        + if self.mob_rng.f32() < precip_now * 0.6 { 1 } else { 0 })
                    .min(18);
                    for _ in 0..want {
                        let dx = self.mob_rng.range(-11.0, 11.0);
                        let dz = self.mob_rng.range(-11.0, 11.0);
                        let x = self.player.pos.x + dx;
                        let z = self.player.pos.z + dz;
                        let y = self.player.pos.y + 9.0 + self.mob_rng.range(0.0, 3.0);
                        if is_solid(self.world.get_block(x.floor() as i32, y.floor() as i32, z.floor() as i32)) {
                            continue;
                        }
                        match kind {
                            crate::world::Precip::Rain => {
                                if wnow == crate::world::Weather::Hail {
                                    // hail: small hard ice pellets falling fast and slanted
                                    let life = 0.5;
                                    self.particles.push(Particle {
                                        pos: Vec3::new(x, y, z),
                                        vel: Vec3::new(2.6, -22.0, 1.2),
                                        life,
                                        max_life: life,
                                        color: [0.82, 0.88, 0.96, 1.0],
                                        gravity: 20.0,
                                    });
                                } else {
                                    let life = 0.55;
                                    self.particles.push(Particle {
                                        pos: Vec3::new(x, y, z),
                                        vel: Vec3::new(1.2, -17.0, 0.5),
                                        life,
                                        max_life: life,
                                        color: [0.55, 0.68, 0.95, 1.0],
                                        gravity: 16.0,
                                    });
                                }
                            }
                            crate::world::Precip::Snow => {
                                if wnow == crate::world::Weather::Blizzard {
                                    // blizzard: dense wind-driven snow streaks
                                    let life = 1.1;
                                    self.particles.push(Particle {
                                        pos: Vec3::new(x, y, z),
                                        vel: Vec3::new(4.8, -4.2, 1.8),
                                        life,
                                        max_life: life,
                                        color: [0.96, 0.98, 1.0, 1.0],
                                        gravity: 2.2,
                                    });
                                } else {
                                    let life = 1.8;
                                    self.particles.push(Particle {
                                        pos: Vec3::new(x, y, z),
                                        vel: Vec3::new(0.5, -2.3, 0.3),
                                        life,
                                        max_life: life,
                                        color: [0.95, 0.97, 1.0, 1.0],
                                        gravity: 4.0,
                                    });
                                }
                            }
                            _ => {}
                        }
                    }
                    let cap = (400 * self.audio.settings().graphics_particles() as usize / 100).max(20);
                    if self.audio.settings().graphics_particles() == 0 {
                        self.particles.clear();
                    } else if self.particles.len() > cap {
                        let excess = self.particles.len() - cap;
                        self.particles.drain(0..excess);
                    }
                }
            }
            if self.world.weather() == crate::world::Weather::Thunder && precip_now > 0.2 {
                self.lightning_timer -= dt;
                if self.lightning_timer <= 0.0 {
                    self.lightning_timer = 3.0 + self.mob_rng.f32() * 5.0;
                    let ang = self.mob_rng.f32() * std::f32::consts::TAU;
                    let dist = 8.0 + self.mob_rng.f32() * 22.0;
                    let lx = (self.player.pos.x + ang.cos() * dist).floor() as i32;
                    let lz = (self.player.pos.z + ang.sin() * dist).floor() as i32;
                    if let Some(hit) = self.world.strike_lightning(lx, lz) {
                        let c = Vec3::new(hit.0 as f32 + 0.5, hit.1 as f32 + 0.5, hit.2 as f32 + 0.5);
                        self.lightning_flash = 1.0;
                        self.audio.play(Sfx::Thunder, Some(c));
                        let pp = self.player.pos + Vec3::new(0.0, 0.9, 0.0);
                        if pp.distance(c) < 3.5 {
                            let k = 1.0 - pp.distance(c) / 3.5;
                            self.player.damage(6.0 * k);
                            self.player_burn = self.player_burn.max(3.0);
                        }
                        for m in self.mobs.iter_mut() {
                            if m.health > 0.0 && (m.pos + Vec3::new(0.0, 0.7, 0.0)).distance(c) < 4.0 {
                                m.health -= 8.0;
                                m.hurt_timer = 0.35;
                                m.burning = m.burning.max(3.0);
                            }
                        }
                        for v in self.villagers.iter_mut() {
                            if v.health > 0.0 && (v.pos + Vec3::new(0.0, 0.9, 0.0)).distance(c) < 4.0 {
                                v.health -= 8.0;
                                v.hurt_timer = 0.35;
                                v.burning = v.burning.max(3.0);
                            }
                        }
                    }
                }
            } else {
                self.lightning_timer = self.lightning_timer.min(1.5);
            }
            // hail pelts an exposed player
            if self.world.is_hail() && precip_now > 0.3 && self.player.mode != GameMode::Creative
                && self.world.exposed_to_sky(self.player.pos.x.floor() as i32, (self.player.pos.y + 1.0).floor() as i32, self.player.pos.z.floor() as i32)
            {
                self.hail_timer += dt;
                if self.hail_timer >= 2.2 {
                    self.hail_timer = 0.0;
                    self.player.damage(1.0);
                }
            } else {
                self.hail_timer = 0.0;
            }
            // seasonal surface water freeze (winter) / thaw (spring/summer), host/local only
            if self.world.dimension == Dimension::Overworld && !self.net_is_client() {
                self.ice_tick += dt;
                if self.ice_tick >= 1.5 {
                    self.ice_tick = 0.0;
                    let (ix, iy, iz) = (
                        self.player.pos.x.floor() as i32,
                        self.player.pos.y.floor() as i32,
                        self.player.pos.z.floor() as i32,
                    );
                    let changes = self.world.tick_seasonal_ice(ix, iy, iz, 10);
                    for ((x, y, z), id) in changes {
                        self.net_block_changed(x, y, z, id);
                        let dx = x as f32 + 0.5 - self.player.pos.x;
                        let dz = z as f32 + 0.5 - self.player.pos.z;
                        if dx * dx + dz * dz < 18.0 * 18.0 && self.mob_rng.f32() < 0.35 {
                            self.spawn_particles_at(Vec3::new(x as f32 + 0.5, y as f32 + 0.6, z as f32 + 0.5), def(id).top, 2);
                        }
                    }
                }
            }
            let smelted = self.world.tick_furnaces(dt);
            for p in smelted {
                self.audio.play(Sfx::FurnaceDone, Some(Vec3::new(p.0 as f32 + 0.5, p.1 as f32 + 0.5, p.2 as f32 + 0.5)));
            }
            let (picked, picked_ids) = self.update_item_entities(dt);
            if self.player.inv.slots.iter().flatten().any(|s| s.id == items::ITEM_MAGNET) {
                let p = self.player.pos + Vec3::new(0.0, 1.0, 0.0);
                for e in self.item_entities.iter_mut() {
                    let to = p - e.pos;
                    let d = to.length();
                    if d < 11.0 && d > 0.2 {
                        e.vel += to / d * (26.0 * dt);
                    }
                }
            }
            for id in picked_ids { self.ach_item(id); }
            for _ in 0..picked.min(3) {
                self.audio.play(Sfx::Pickup, None);
            }
            self.update_particles(dt);
            self.update_fishing(dt);
            self.update_spell_projectiles(dt);
            self.update_thrown(dt);
            self.spawn_ambient_particles(dt);
            self.save_timer += dt;
            if self.save_timer > 20.0 {
                self.save_timer = 0.0;
                self.save_game_async();
            }
        } else {
            self.jump_pressed = false;
            self.mouse_left = false;
            self.mouse_right = false;
            self.breaking = None;
            self.break_progress = 0.0;
            // furnaces keep smelting while their UI is open so progress is visible live
            if self.inventory_open && !self.in_menu && self.loading.is_none() {
                self.world.tick_furnaces(dt);
            }
        }
        if self.dead {
            self.death_timer = (self.death_timer + dt).min(30.0);
        }
        if self.net.is_some() && self.loading.is_none() && !self.in_menu {
            self.update_net(dt);
        }
        if self.loading.is_none() {
            self.update_chunks(dt);
        }
        self.update_epochs();
        self.update_audio(dt);
        self.render();
        let limit = self.audio.settings().graphics_fps_limit();
        if limit > 0 {
            // explicit FPS cap (e.g. 30/60/120/240); unlimited lets the present mode decide
            let target = 1.0 / limit as f32;
            loop {
                let left = target - frame_start.elapsed().as_secs_f32();
                if left <= 0.0 {
                    break;
                }
                if left > 0.003 {
                    std::thread::sleep(std::time::Duration::from_secs_f32(left - 0.0025));
                } else {
                    std::hint::spin_loop();
                }
            }
        }
    }

    /// Monster spawners within 13 blocks of the player spawn a zombie next to themselves every
    /// few seconds while the mob population is below the cap.
    fn tick_spawners(&mut self) {
        if self.mobs.len() >= 18 {
            return;
        }
        let p = self.player.pos;
        let (px, py, pz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        let mut found: Vec<(i32, i32, i32)> = Vec::new();
        for sy in (py - 9).max(1)..=(py + 8).min(crate::world::WORLD_HEIGHT as i32 - 2) {
            for sz in (pz - 13)..=(pz + 13) {
                for sx in (px - 13)..=(px + 13) {
                    if self.world.get_block(sx, sy, sz) == SPAWNER {
                        let d2 = (sx as f32 + 0.5 - p.x).powi(2) + (sy as f32 + 0.5 - p.y).powi(2) + (sz as f32 + 0.5 - p.z).powi(2);
                        if d2 <= 13.0 * 13.0 {
                            found.push((sx, sy, sz));
                        }
                    }
                }
            }
        }
        for (sx, sy, sz) in found.into_iter().take(2) {
            let Renderer { world, mobs, mob_rng, .. } = self;
            if mobs::spawn_zombie_near(world, mobs, mob_rng, sx, sy, sz) {
                self.spawn_particles_at(Vec3::new(sx as f32 + 0.5, sy as f32 + 0.7, sz as f32 + 0.5), atlas::t::SPAWNER, 6);
            }
        }
    }

    fn build_input(&self) -> Input {
        let k = |c: KeyCode| self.keys.contains(&c);
        let jump = k(KeyCode::Space);
        let input = Input {
            forward: k(KeyCode::KeyW) || k(KeyCode::ArrowUp),
            back: k(KeyCode::KeyS) || k(KeyCode::ArrowDown),
            left: k(KeyCode::KeyA) || k(KeyCode::ArrowLeft),
            right: k(KeyCode::KeyD) || k(KeyCode::ArrowRight),
            jump,
            jump_pressed: self.jump_pressed && !self.prev_jump,
            sneak: k(KeyCode::ShiftLeft) || k(KeyCode::ShiftRight),
            sprint: k(KeyCode::ControlLeft) || k(KeyCode::ControlRight),
            descend: k(KeyCode::KeyC),
        };
        input
    }

    /// Caravan and meteor-shower random world events (Overworld only).
    fn start_trial(&mut self, center: Vec3) {
        if self.trial_wave > 0 {
            self.toast = Some(("TRIAL IN PROGRESS".into(), 1.6));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        if self.trial_cd > 0.0 {
            self.toast = Some(("ALTAR RECHARGING".into(), 1.6));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        self.trial_wave = 1;
        self.trial_timer = 3.0;
        self.trial_center = Some(center);
        self.spawn_trial_wave(1, center);
        self.toast = Some(("TRIAL WAVE 1/3".into(), 2.2));
        self.audio.play(Sfx::Craft, Some(center));
        self.spawn_particles_at(center, atlas::t::AMETHYST_BLOCK, 16);
    }

    fn spawn_trial_wave(&mut self, wave: u8, center: Vec3) {
        use mobs::MobKind::*;
        let list: Vec<mobs::MobKind> = match wave {
            1 => vec![Zombie, Zombie, Zombie, Skeleton, Skeleton],
            2 => vec![Raider, Raider, Scorpion, Scorpion, CrystalCrawler],
            _ => vec![ArenaChampion, Raider, Raider],
        };
        let n = list.len();
        for (i, kind) in list.into_iter().enumerate() {
            let ang = i as f32 / n as f32 * std::f32::consts::TAU + self.mob_rng.f32() * 0.5;
            let r = 4.0 + self.mob_rng.f32() * 3.0;
            let x = (center.x + ang.cos() * r).floor() as i32;
            let z = (center.z + ang.sin() * r).floor() as i32;
            let y = self
                .world
                .highest_solid(x, z)
                .map(|h| h as f32 + 1.02)
                .unwrap_or(center.y);
            let mut m = mobs::Mob::new(kind, Vec3::new(x as f32 + 0.5, y, z as f32 + 0.5));
            m.trial = true;
            m.yaw = self.player.yaw + std::f32::consts::PI;
            self.mobs.push(m);
        }
    }

    fn update_trial(&mut self, dt: f32) {
        if self.trial_cd > 0.0 {
            self.trial_cd = (self.trial_cd - dt).max(0.0);
        }
        if self.trial_wave == 0 {
            return;
        }
        if let Some(c) = self.trial_center {
            let dx = self.player.pos.x - c.x;
            let dz = self.player.pos.z - c.z;
            if dx * dx + dz * dz > 90.0 * 90.0 {
                for m in self.mobs.iter_mut() {
                    if m.trial {
                        m.health = 0.0;
                    }
                }
                self.trial_wave = 0;
                self.trial_center = None;
                self.trial_cd = 20.0;
                self.toast = Some(("TRIAL ABANDONED".into(), 2.0));
                return;
            }
        }
        let alive = self.mobs.iter().filter(|m| m.trial && m.health > 0.0).count();
        if alive == 0 {
            self.trial_timer -= dt;
            if self.trial_timer <= 0.0 {
                if self.trial_wave < 3 {
                    self.trial_wave += 1;
                    self.trial_timer = 3.0;
                    let c = self.trial_center.unwrap_or(self.player.pos);
                    self.spawn_trial_wave(self.trial_wave, c);
                    self.toast = Some((format!("TRIAL WAVE {}/3", self.trial_wave), 2.2));
                    self.audio.play(Sfx::Thunder, Some(c));
                } else {
                    let c = self.trial_center.unwrap_or(self.player.pos);
                    self.trial_wave = 0;
                    self.trial_center = None;
                    self.trial_cd = 90.0;
                    let drops = [
                        ItemStack::new(items::ITEM_DIAMOND, 2),
                        ItemStack::new(items::ITEM_GOLD_INGOT, 3),
                        ItemStack::new(items::ITEM_RUNE_STORM, 1),
                        ItemStack::new(items::ITEM_GOLDEN_BREAD, 1),
                    ];
                    for st in drops {
                        self.scatter_item(c, st);
                    }
                    if self.mob_rng.f32() < 0.75 {
                        self.scatter_item(c, ItemStack::new(items::ITEM_DRAGON_SCALE, 1));
                    }
                    self.ach("trial");
                    self.toast = Some(("TRIAL COMPLETE! REWARDS DROPPED".into(), 2.8));
                    self.audio.play(Sfx::Craft, Some(c));
                    self.spawn_particles_at(c, atlas::t::GOLD_BLOCK, 24);
                }
            }
        } else {
            self.trial_timer = 3.0;
        }
    }

    /// Engineering automation: conveyors push entities every 0.2 s; hoppers relay one item
    /// from the container above (or nearby drops) into the container below; sprinklers speed
    /// up crop growth and harvesters collect ripe crops in a 7x7 area every 1.2 s.
    fn tick_automation(&mut self, dt: f32) {
        self.auto_tick += dt;
        if self.auto_tick < 0.2 {
            return;
        }
        let step = self.auto_tick;
        self.auto_tick = 0.0;
        self.auto_crop_tick += step;
        let crop_due = self.auto_crop_tick >= 1.2;
        if crop_due {
            self.auto_crop_tick = 0.0;
        }
        let px = self.player.pos.x.floor() as i32;
        let py = self.player.pos.y.floor() as i32;
        let pz = self.player.pos.z.floor() as i32;
        let r = 9i32;
        let mut hoppers: Vec<(i32, i32, i32)> = Vec::new();
        let mut conveyors: Vec<((i32, i32, i32), u8)> = Vec::new();
        let mut sprinklers: Vec<(i32, i32, i32)> = Vec::new();
        let mut harvesters: Vec<(i32, i32, i32)> = Vec::new();
        for y in (py - 3)..=(py + 3) {
            for z in (pz - r)..=(pz + r) {
                for x in (px - r)..=(px + r) {
                    let id = self.world.get_block(x, y, z);
                    match id {
                        HOPPER => hoppers.push((x, y, z)),
                        CONVEYOR => {
                            let f = self.world.conveyors.get(&(x, y, z)).copied().unwrap_or(0);
                            conveyors.push(((x, y, z), f));
                        }
                        SPRINKLER if crop_due => sprinklers.push((x, y, z)),
                        HARVESTER if crop_due => harvesters.push((x, y, z)),
                        _ => {}
                    }
                }
            }
        }
        // conveyors: push dropped items, mobs and the standing player along their facing
        for ((x, y, z), facing) in conveyors {
            let (dx, dz) = crate::world::HORIZ_FACING[facing as usize % 4];
            let (fx, fz) = (dx as f32, dz as f32);
            let (x0, x1) = (x as f32, x as f32 + 1.0);
            let (z0, z1) = (z as f32, z as f32 + 1.0);
            let (y0, y1) = (y as f32 - 0.1, y as f32 + 1.45);
            for e in self.item_entities.iter_mut() {
                if e.pos.x >= x0 && e.pos.x < x1 && e.pos.z >= z0 && e.pos.z < z1 && e.pos.y >= y0 && e.pos.y < y1 {
                    e.vel.x += fx * 5.0 * step;
                    e.vel.z += fz * 5.0 * step;
                }
            }
            for m in self.mobs.iter_mut() {
                if !m.ridden && m.pos.x >= x0 - 0.3 && m.pos.x < x1 + 0.3 && m.pos.z >= z0 - 0.3 && m.pos.z < z1 + 0.3 && m.pos.y >= y0 && m.pos.y < y1 + 0.5 {
                    m.vel.x += fx * 3.0 * step;
                    m.vel.z += fz * 3.0 * step;
                }
            }
            let pp = self.player.pos;
            if pp.x >= x0 && pp.x < x1 && pp.z >= z0 && pp.z < z1 && pp.y >= y0 && pp.y < y1 && self.player.on_ground {
                self.player.vel.x += fx * 7.0 * step;
                self.player.vel.z += fz * 7.0 * step;
            }
        }
        if self.net_is_client() {
            return;
        }
        for hp in hoppers {
            self.process_hopper(hp);
        }
        // sprinklers: add growth seconds to crops in a 7x7 area
        for (x, y, z) in sprinklers {
            let mut wet = false;
            for dy in 0..=1i32 {
                for dz in -3..=3i32 {
                    for dx in -3..=3i32 {
                        let pos = (x + dx, y + dy, z + dz);
                        let b = self.world.get_block(pos.0, pos.1, pos.2);
                        if crate::block::is_crop(b) && self.world.crop_growth.contains_key(&pos) {
                            *self.world.crop_growth.get_mut(&pos).unwrap() += 0.9;
                            wet = true;
                        }
                    }
                }
            }
            if wet && self.mob_rng.f32() < 0.5 {
                self.spawn_particles_at(Vec3::new(x as f32 + 0.5, y as f32 + 0.95, z as f32 + 0.5), atlas::t::WATER, 4);
            }
        }
        // harvesters: collect ripe crops in a 7x7 area, dropping their harvest
        for (x, y, z) in harvesters {
            let mut did = false;
            for dy in 0..=1i32 {
                for dz in -3..=3i32 {
                    for dx in -3..=3i32 {
                        let (cx, cy, cz) = (x + dx, y + dy, z + dz);
                        let b = self.world.get_block(cx, cy, cz);
                        if !crate::block::is_crop(b) || crate::block::crop_stage(b) < 2 {
                            continue;
                        }
                        if self.world.set_block(cx, cy, cz, AIR) {
                            self.world.crop_growth.remove(&(cx, cy, cz));
                            self.net_block_changed(cx, cy, cz, AIR);
                            let c = Vec3::new(cx as f32 + 0.5, cy as f32 + 0.4, cz as f32 + 0.5);
                            for drop in items::crop_harvest(b, &mut self.mob_rng) {
                                self.scatter_item(c, drop);
                            }
                            self.spawn_particles_at(c, def(b).top, 4);
                            did = true;
                        }
                    }
                }
            }
            if did {
                self.audio.play(Sfx::MiningHit(HARVESTER), Some(Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5)));
            }
        }
    }

    fn process_hopper(&mut self, hp: (i32, i32, i32)) {
        let (x, y, z) = hp;
        let above = (x, y + 1, z);
        let below = (x, y - 1, z);
        let above_id = self.world.get_block(above.0, above.1, above.2);
        let below_id = self.world.get_block(below.0, below.1, below.2);
        // peek one item from the source: container above, else drops sitting above the hopper
        let src_stack = if matches!(above_id, CHEST | BARREL) {
            self.world.chests.get(&above).and_then(|c| {
                c.slots.iter().flatten().next().copied()
            })
        } else if above_id == FURNACE {
            self.world.furnaces.get(&above).and_then(|f| f.output)
        } else {
            self.item_entities
                .iter()
                .find(|e| {
                    e.item.count > 0
                        && e.pos.x >= x as f32
                        && e.pos.x < x as f32 + 1.0
                        && e.pos.z >= z as f32
                        && e.pos.z < z as f32 + 1.0
                        && e.pos.y >= y as f32
                        && e.pos.y < y as f32 + 2.0
                })
                .map(|e| e.item)
        };
        let Some(st) = src_stack else { return };
        let one = ItemStack { count: 1, ..st };
        // can the destination below accept it?
        let can_dest = match below_id {
            CHEST | BARREL => self.world.chests.get(&below).map_or(false, |c| can_put_in_slots(&c.slots[..], one)),
            FURNACE => self.world.furnaces.get(&below).map_or(false, |f| {
                (items::smelt_result(one.id).is_some() && can_put_slot(&f.input, one))
                    || (items::fuel_value(one.id).is_some() && can_put_slot(&f.fuel, one))
            }),
            _ => false,
        };
        if !can_dest {
            return;
        }
        // take one item from the source
        let taken = if matches!(above_id, CHEST | BARREL) {
            self.world.chests.get_mut(&above).and_then(|c| take_one_from_slots(&mut c.slots[..]))
        } else if above_id == FURNACE {
            self.world.furnaces.get_mut(&above).and_then(|f| take_one_slot(&mut f.output))
        } else {
            if let Some(i) = self.item_entities.iter().position(|e| {
                e.item.count > 0
                    && e.pos.x >= x as f32
                    && e.pos.x < x as f32 + 1.0
                    && e.pos.z >= z as f32
                    && e.pos.z < z as f32 + 1.0
                    && e.pos.y >= y as f32
                    && e.pos.y < y as f32 + 2.0
            }) {
                let st = self.item_entities[i].item;
                self.item_entities[i].item.count -= 1;
                if self.item_entities[i].item.count == 0 {
                    let nid = self.item_entities[i].net_id;
                    self.item_entities.remove(i);
                    if nid != 0 {
                        self.broadcast_net(&crate::net::ServerMsg::ItemRemove { id: nid });
                    }
                }
                Some(ItemStack { count: 1, ..st })
            } else {
                None
            }
        };
        let Some(taken) = taken else { return };
        // put into the destination
        match below_id {
            CHEST | BARREL => {
                if let Some(c) = self.world.chests.get_mut(&below) {
                    if !put_one_in_slots(&mut c.slots[..], taken) {
                        self.scatter_item(Vec3::new(x as f32 + 0.5, y as f32 + 1.2, z as f32 + 0.5), taken);
                    }
                }
            }
            FURNACE => {
                let mut placed = false;
                if let Some(f) = self.world.furnaces.get_mut(&below) {
                    if items::smelt_result(taken.id).is_some() && can_put_slot(&f.input, taken) {
                        put_one_slot(&mut f.input, taken);
                        placed = true;
                    } else if items::fuel_value(taken.id).is_some() && can_put_slot(&f.fuel, taken) {
                        put_one_slot(&mut f.fuel, taken);
                        placed = true;
                    }
                }
                if !placed {
                    self.scatter_item(Vec3::new(x as f32 + 0.5, y as f32 + 1.2, z as f32 + 0.5), taken);
                }
            }
            _ => {}
        }
    }

    fn update_events(&mut self, dt: f32) {
        // ---- wandering caravan ----
        self.caravan_timer -= dt;
        if self.caravan.is_none() && self.caravan_timer <= 0.0 && self.world.daylight() > 0.55 {
            if !self.spawn_caravan_near_player() {
                self.caravan_timer = 12.0;
            }
        }
        if let Some(c) = self.caravan.as_mut() {
            c.life -= dt;
            let mut despawn = c.life <= 0.0;
            let speed = 1.35;
            let nx = c.pos.x + c.dir.x * speed * dt;
            let nz = c.pos.z + c.dir.z * speed * dt;
            let col = self.world.column_info(nx.floor() as i32, nz.floor() as i32);
            let ok = col.height > crate::world::SEA_LEVEL + 1
                && (col.height as f32 - (c.pos.y - 1.02)).abs() <= 1.2;
            if ok {
                c.pos.x = nx;
                c.pos.z = nz;
                c.pos.y = col.height as f32 + 1.02;
                c.phase += dt * 3.2;
            } else {
                c.dir = Vec3::new(-c.dir.z, 0.0, c.dir.x);
                c.yaw = c.dir.x.atan2(c.dir.z);
            }
            if c.pos.distance(self.player.pos) > 150.0 {
                despawn = true;
            }
            if despawn {
                self.caravan = None;
            }
        }

        // ---- meteor shower ----
        let day = (self.world.time / DAY_LENGTH) as i64;
        if self.world.daylight() < 0.22 && day != self.meteor_day {
            self.meteor_day = day;
            if self.mob_rng.f32() < 0.55 {
                self.meteor_shower_left = 5 + (self.mob_rng.f32() * 4.0) as u32;
                self.meteor_spawn_timer = 1.5;
                self.toast = Some(("METEOR SHOWER TONIGHT!".into(), 2.8));
            }
        }
        if self.meteor_shower_left > 0 {
            self.meteor_spawn_timer -= dt;
            if self.meteor_spawn_timer <= 0.0 {
                self.meteor_spawn_timer = 1.0 + self.mob_rng.f32() * 1.6;
                self.meteor_shower_left -= 1;
                let ang = self.mob_rng.f32() * std::f32::consts::TAU;
                let dist = 10.0 + self.mob_rng.f32() * 26.0;
                let tx = self.player.pos.x + ang.cos() * dist;
                let tz = self.player.pos.z + ang.sin() * dist;
                let col = self.world.column_info(tx.floor() as i32, tz.floor() as i32);
                if col.height > crate::world::SEA_LEVEL {
                    let ty = col.height as f32 + 0.5;
                    let start = Vec3::new(
                        tx + (self.mob_rng.f32() - 0.5) * 4.0,
                        ty + 42.0,
                        tz + (self.mob_rng.f32() - 0.5) * 4.0,
                    );
                    let target = Vec3::new(
                        tx + (self.mob_rng.f32() - 0.5) * 2.0,
                        ty,
                        tz + (self.mob_rng.f32() - 0.5) * 2.0,
                    );
                    let vel = (target - start).normalize_or_zero() * 26.0;
                    self.meteors.push(Meteor { pos: start, vel, trail: 0.0 });
                }
            }
        }
        let mut impacts: Vec<Vec3> = Vec::new();
        let mut i = 0;
        while i < self.meteors.len() {
            let (pos, vel, emit) = {
                let m = &mut self.meteors[i];
                m.pos += m.vel * dt;
                m.trail -= dt;
                let emit = m.trail <= 0.0;
                if emit {
                    m.trail = 0.025;
                }
                (m.pos, m.vel, emit)
            };
            let hit_block = is_solid(self.world.get_block(
                pos.x.floor() as i32,
                pos.y.floor() as i32,
                pos.z.floor() as i32,
            ));
            if hit_block || pos.y <= crate::world::SEA_LEVEL as f32 - 2.0 {
                impacts.push(pos);
                self.meteors.remove(i);
                continue;
            }
            if emit {
                for k in 0..2 {
                    let j = 0.7 + self.mob_rng.f32() * 0.6;
                    self.particles.push(Particle {
                        pos: pos
                            + Vec3::new(
                                (self.mob_rng.f32() - 0.5) * 0.35,
                                (self.mob_rng.f32() - 0.5) * 0.35,
                                (self.mob_rng.f32() - 0.5) * 0.35,
                            ),
                        vel: -vel * 0.06
                            + Vec3::new(
                                (self.mob_rng.f32() - 0.5) * 1.5,
                                0.6,
                                (self.mob_rng.f32() - 0.5) * 1.5,
                            ),
                        life: 0.45,
                        max_life: 0.45,
                        color: if k == 0 {
                            [j, 0.62 * j, 0.20, 1.0]
                        } else {
                            [1.0, 0.9 * j, 0.55, 1.0]
                        },
                        gravity: 4.0,
                    });
                }
            }
            i += 1;
        }
        for pos in impacts {
            self.meteor_impact(pos);
        }

        // ---- sandstorm (desert / badlands daytime) ----
        if self.sandstorm_left > 0.0 {
            self.sandstorm_left = (self.sandstorm_left - dt).max(0.0);
            let p = self.player.pos;
            let n = if self.audio.settings().graphics_particles() >= 50 { 2 } else { 1 };
            for _ in 0..n {
                let ang = self.mob_rng.f32() * std::f32::consts::TAU;
                let dist = 4.0 + self.mob_rng.f32() * 14.0;
                let x = p.x + ang.cos() * dist;
                let z = p.z + ang.sin() * dist;
                let y = p.y + (self.mob_rng.f32() - 0.25) * 6.0;
                let b = self.world.get_block(x.floor() as i32, y.floor() as i32, z.floor() as i32);
                if b != AIR && b != TALL_GRASS && b != DRY_GRASS && b != DEAD_BUSH {
                    continue;
                }
                let life = 0.9 + self.mob_rng.f32() * 0.9;
                let j = 0.75 + self.mob_rng.f32() * 0.35;
                self.particles.push(Particle {
                    pos: Vec3::new(x, y, z),
                    vel: Vec3::new(3.5 + self.mob_rng.f32() * 2.5, 0.4 + self.mob_rng.f32() * 0.8, 1.0 + self.mob_rng.f32() * 1.5),
                    life,
                    max_life: life,
                    color: [0.80 * j, 0.62 * j, 0.38 * j, 1.0],
                    gravity: 0.6,
                });
            }
            let pct = self.audio.settings().graphics_particles() as usize;
            if pct > 0 {
                let cap = (400 * pct / 100).max(20);
                if self.particles.len() > cap {
                    let excess = self.particles.len() - cap;
                    self.particles.drain(0..excess);
                }
            }
            if self.sandstorm_left <= 0.0 {
                self.sandstorm_cd = 600.0 + self.mob_rng.f32() * 600.0;
            }
        } else if self.sandstorm_cd > 0.0 {
            self.sandstorm_cd -= dt;
            if self.sandstorm_cd <= 0.0 {
                let p = self.player.pos;
                let b = self.world.column_info(p.x.floor() as i32, p.z.floor() as i32).biome;
                if self.world.daylight() > 0.55 && matches!(b, crate::world::Biome::Desert | crate::world::Biome::Badlands) {
                    self.sandstorm_left = 42.0;
                    self.toast = Some(("SANDSTORM INCOMING!".into(), 2.8));
                } else {
                    self.sandstorm_cd = 15.0;
                }
            }
        }

        // ---- volcanic ashfall (Volcanic Wastes) ----
        if self.ashfall_left > 0.0 {
            self.ashfall_left = (self.ashfall_left - dt).max(0.0);
            let p = self.player.pos;
            let n = if self.audio.settings().graphics_particles() >= 50 { 3 } else { 1 };
            for _ in 0..n {
                let ang = self.mob_rng.f32() * std::f32::consts::TAU;
                let dist = 2.0 + self.mob_rng.f32() * 14.0;
                let x = p.x + ang.cos() * dist;
                let z = p.z + ang.sin() * dist;
                let y = p.y + 7.0 + self.mob_rng.f32() * 2.0;
                let ember = self.mob_rng.f32() < 0.22;
                let life = 1.4 + self.mob_rng.f32() * 1.2;
                let j = 0.7 + self.mob_rng.f32() * 0.4;
                let col = if ember { [1.0, 0.50, 0.16, 1.0] } else { [0.42 * j, 0.39 * j, 0.38 * j, 1.0] };
                self.particles.push(Particle {
                    pos: Vec3::new(x, y, z),
                    vel: Vec3::new(0.6 + self.mob_rng.f32() * 0.8, if ember { 0.7 } else { -1.5 - self.mob_rng.f32() }, 0.2),
                    life,
                    max_life: life,
                    color: col,
                    gravity: if ember { -0.4 } else { 0.6 },
                });
            }
            let pct = self.audio.settings().graphics_particles() as usize;
            if pct > 0 {
                let cap = (400 * pct / 100).max(20);
                if self.particles.len() > cap {
                    let excess = self.particles.len() - cap;
                    self.particles.drain(0..excess);
                }
            }
            if self.ashfall_left <= 0.0 {
                self.ashfall_cd = 220.0 + self.mob_rng.f32() * 180.0;
            }
        } else if self.ashfall_cd > 0.0 {
            self.ashfall_cd -= dt;
            if self.ashfall_cd <= 0.0 {
                let p = self.player.pos;
                let b = self.world.column_info(p.x.floor() as i32, p.z.floor() as i32).biome;
                if matches!(b, crate::world::Biome::VolcanicWastes) {
                    self.ashfall_left = 34.0;
                    self.toast = Some(("ASHFALL BEGINS!".into(), 2.8));
                } else {
                    self.ashfall_cd = 20.0;
                }
            }
        }

        // ---- wild bloom: spring/summer flowers spread over nearby grass ----
        if self.bloom_left > 0.0 {
            self.bloom_left = (self.bloom_left - dt).max(0.0);
            self.bloom_tick -= dt;
            let p = self.player.pos;
            // drifting petals near the player
            if self.mob_rng.f32() < 0.45 {
                let ang = self.mob_rng.f32() * std::f32::consts::TAU;
                let dist = 2.0 + self.mob_rng.f32() * 10.0;
                let x = p.x + ang.cos() * dist;
                let z = p.z + ang.sin() * dist;
                let y = p.y + (self.mob_rng.f32() - 0.2) * 4.0;
                let life = 1.8 + self.mob_rng.f32() * 1.2;
                let col = match (self.mob_rng.f32() * 3.0) as u8 {
                    0 => [1.0, 0.62, 0.74, 1.0],
                    1 => [1.0, 0.88, 0.46, 1.0],
                    _ => [0.98, 0.96, 0.86, 1.0],
                };
                self.particles.push(Particle {
                    pos: Vec3::new(x, y, z),
                    vel: Vec3::new((self.mob_rng.f32() - 0.5) * 1.2, 0.25, (self.mob_rng.f32() - 0.5) * 1.2),
                    life,
                    max_life: life,
                    color: col,
                    gravity: 0.35,
                });
            }
            if self.bloom_tick <= 0.0 {
                self.bloom_tick = 0.35;
                if !self.net_is_client() {
                    let px = p.x.floor() as i32;
                    let pz = p.z.floor() as i32;
                    for _ in 0..3 {
                        let x = px + self.mob_rng.range(-12.0, 12.0) as i32;
                        let z = pz + self.mob_rng.range(-12.0, 12.0) as i32;
                        if !self.world.is_loaded(x, z) {
                            continue;
                        }
                        let col = self.world.column_info(x, z);
                        if !matches!(
                            col.biome,
                            crate::world::Biome::GoldenSteppe
                                | crate::world::Biome::FlowerMeadow
                                | crate::world::Biome::Plains
                                | crate::world::Biome::BirchGrove
                                | crate::world::Biome::Moor
                        ) {
                            continue;
                        }
                        let y = col.height;
                        let top = self.world.get_block(x, y, z);
                        if !matches!(top, GRASS | SAVANNA_GRASS) || self.world.get_block(x, y + 1, z) != AIR {
                            continue;
                        }
                        if self.mob_rng.f32() < 0.75 {
                            let flower = match (self.mob_rng.f32() * 4.0) as u8 {
                                0 => POPPY,
                                1 => DANDELION,
                                2 => BLUE_FLOWER,
                                _ => WHITE_FLOWER,
                            };
                            if self.world.set_block(x, y + 1, z, flower) {
                                self.net_block_changed(x, y + 1, z, flower);
                                self.spawn_particles_at(Vec3::new(x as f32 + 0.5, y as f32 + 1.3, z as f32 + 0.5), def(flower).top, 3);
                            }
                        }
                    }
                }
            }
            if self.bloom_left <= 0.0 {
                self.bloom_cd = 180.0 + self.mob_rng.f32() * 140.0;
            }
        } else if self.bloom_cd > 0.0 {
            self.bloom_cd -= dt;
            if self.bloom_cd <= 0.0 {
                let p = self.player.pos;
                let b = self.world.column_info(p.x.floor() as i32, p.z.floor() as i32).biome;
                let season = self.world.season();
                let ok = self.world.dimension == Dimension::Overworld
                    && matches!(season, crate::world::Season::Spring | crate::world::Season::Summer)
                    && matches!(
                        b,
                        crate::world::Biome::GoldenSteppe
                            | crate::world::Biome::FlowerMeadow
                            | crate::world::Biome::Plains
                            | crate::world::Biome::BirchGrove
                            | crate::world::Biome::Moor
                    );
                if ok {
                    self.bloom_left = 26.0;
                    self.bloom_tick = 0.0;
                    self.toast = Some(("WILD BLOOM!".into(), 2.6));
                } else {
                    self.bloom_cd = 20.0;
                }
            }
        }

        // ---- winter gift chest appears on a nearby land spot during winter ----
        if self.world.dimension == Dimension::Overworld
            && self.world.season() == crate::world::Season::Winter
            && !self.net_is_client()
        {
            if self.gift_cd > 0.0 {
                self.gift_cd -= dt;
            }
            if self.gift_cd <= 0.0 {
                let p = self.player.pos;
                let mut placed = None;
                for _ in 0..26 {
                    let ang = self.mob_rng.f32() * std::f32::consts::TAU;
                    let dist = 10.0 + self.mob_rng.f32() * 22.0;
                    let x = (p.x + ang.cos() * dist).floor() as i32;
                    let z = (p.z + ang.sin() * dist).floor() as i32;
                    if !self.world.is_loaded(x, z) {
                        continue;
                    }
                    let col = self.world.column_info(x, z);
                    if matches!(
                        col.biome,
                        crate::world::Biome::Ocean
                            | crate::world::Biome::FrozenOcean
                            | crate::world::Biome::Beach
                            | crate::world::Biome::Swamp
                            | crate::world::Biome::VolcanicWastes
                    ) || col.height < crate::world::SEA_LEVEL + 1
                        || col.height > crate::world::WORLD_HEIGHT as i32 - 6
                    {
                        continue;
                    }
                    let h = col.height;
                    let surf = self.world.get_block(x, h, z);
                    if !is_solid(surf) || is_liquid(surf) || is_plant(surf) {
                        continue;
                    }
                    if self.world.get_block(x, h + 1, z) != AIR || self.world.get_block(x, h + 2, z) != AIR {
                        continue;
                    }
                    placed = Some((x, h + 1, z));
                    break;
                }
                if let Some((x, y, z)) = placed {
                    if self.world.set_block(x, y, z, CHEST) {
                        let loot = items::winter_gift_loot(self.world.seed, x, y, z);
                        self.world.chests.insert((x, y, z), loot);
                        self.net_block_changed(x, y, z, CHEST);
                        let c = Vec3::new(x as f32 + 0.5, y as f32 + 0.7, z as f32 + 0.5);
                        let dx = x as f32 - p.x;
                        let dz = z as f32 - p.z;
                        let dir = items::compass_direction(dx, dz);
                        let dist = (dx * dx + dz * dz).sqrt();
                        self.toast = Some((format!("WINTER GIFT: {} {:.0}m", dir, dist), 3.0));
                        self.audio.play(Sfx::Craft, Some(c));
                        self.spawn_particles_at(c, atlas::t::SNOW, 10);
                        self.gift_cd = 480.0 + self.mob_rng.f32() * 240.0;
                    } else {
                        self.gift_cd = 15.0;
                    }
                } else {
                    self.gift_cd = 15.0;
                }
            }
        }

        // ---- fishing frenzy: sea sparkle event, faster bites and richer loot ----
        if self.frenzy_left > 0.0 {
            self.frenzy_left = (self.frenzy_left - dt).max(0.0);
            let p = self.player.pos;
            if self.mob_rng.f32() < 0.45 {
                let ang = self.mob_rng.f32() * std::f32::consts::TAU;
                let dist = 2.0 + self.mob_rng.f32() * 9.0;
                let life = 0.7 + self.mob_rng.f32() * 0.6;
                let j = 0.7 + self.mob_rng.f32() * 0.3;
                self.particles.push(Particle {
                    pos: Vec3::new(p.x + ang.cos() * dist, p.y + 0.2 + self.mob_rng.f32() * 1.6, p.z + ang.sin() * dist),
                    vel: Vec3::new(0.2, 0.9, 0.2),
                    life,
                    max_life: life,
                    color: [0.45 * j, 0.85 * j, 1.0, 1.0],
                    gravity: -0.4,
                });
            }
            if self.frenzy_left <= 0.0 {
                self.frenzy_cd = 200.0 + self.mob_rng.f32() * 160.0;
            }
        } else if self.frenzy_cd > 0.0 {
            self.frenzy_cd -= dt;
            if self.frenzy_cd <= 0.0 {
                let p = self.player.pos;
                let b = self.world.column_info(p.x.floor() as i32, p.z.floor() as i32).biome;
                let near_sea = self.near_water
                    || matches!(b, crate::world::Biome::Ocean | crate::world::Biome::Beach | crate::world::Biome::FrozenOcean);
                if self.world.dimension == Dimension::Overworld && near_sea {
                    self.frenzy_left = 35.0;
                    self.toast = Some(("FISHING FRENZY!".into(), 2.6));
                    self.audio.play(Sfx::Splash, Some(p));
                } else {
                    self.frenzy_cd = 20.0;
                }
            }
        }

        // ---- message in a bottle washes ashore on a nearby beach ----
        if !self.net_is_client() {
            if self.bottle_cd > 0.0 {
                self.bottle_cd -= dt;
            }
            if self.bottle_cd <= 0.0 {
                let p = self.player.pos;
                let mut placed = None;
                for _ in 0..28 {
                    let ang = self.mob_rng.f32() * std::f32::consts::TAU;
                    let dist = 12.0 + self.mob_rng.f32() * 32.0;
                    let x = (p.x + ang.cos() * dist).floor() as i32;
                    let z = (p.z + ang.sin() * dist).floor() as i32;
                    if !self.world.is_loaded(x, z) {
                        continue;
                    }
                    let col = self.world.column_info(x, z);
                    if col.biome != crate::world::Biome::Beach || col.height < crate::world::SEA_LEVEL || col.height > crate::world::SEA_LEVEL + 3 {
                        continue;
                    }
                    let h = col.height;
                    let surf = self.world.get_block(x, h, z);
                    if !matches!(surf, SAND | GRAVEL) || self.world.get_block(x, h + 1, z) != AIR {
                        continue;
                    }
                    placed = Some((x, h, z));
                    break;
                }
                if let Some((x, h, z)) = placed {
                    let pos = Vec3::new(x as f32 + 0.5, h as f32 + 1.25, z as f32 + 0.5);
                    self.scatter_item(pos, ItemStack::new(items::ITEM_TREASURE_MAP, 1));
                    let dx = x as f32 - p.x;
                    let dz = z as f32 - p.z;
                    let dir = items::compass_direction(dx, dz);
                    let dist = (dx * dx + dz * dz).sqrt();
                    self.toast = Some((format!("MESSAGE IN A BOTTLE ASHORE: {} {:.0}m", dir, dist), 3.2));
                    self.audio.play(Sfx::Splash, Some(pos));
                    self.bottle_cd = 380.0 + self.mob_rng.f32() * 220.0;
                } else {
                    self.bottle_cd = 15.0;
                }
            }
        }

        // ---- treasure chest washed ashore on a nearby beach ----
        if self.beach_chest_cd > 0.0 {
            self.beach_chest_cd -= dt;
        }
        if self.beach_chest_cd <= 0.0 {
            if self.world.daylight() <= 0.5 {
                self.beach_chest_cd = 5.0;
            } else {
                let p = self.player.pos;
                let mut placed = None;
                for _ in 0..18 {
                    let ang = self.mob_rng.f32() * std::f32::consts::TAU;
                    let dist = 14.0 + self.mob_rng.f32() * 26.0;
                    let x = (p.x + ang.cos() * dist).floor() as i32;
                    let z = (p.z + ang.sin() * dist).floor() as i32;
                    if !self.world.is_loaded(x, z) {
                        continue;
                    }
                    let col = self.world.column_info(x, z);
                    if col.biome != crate::world::Biome::Beach
                        || col.height < crate::world::SEA_LEVEL
                        || col.height > crate::world::SEA_LEVEL + 3
                    {
                        continue;
                    }
                    let top_y = col.height;
                    let surf = self.world.get_block(x, top_y, z);
                    if !matches!(surf, SAND | GRAVEL) {
                        continue;
                    }
                    if self.world.get_block(x, top_y + 1, z) != AIR {
                        continue;
                    }
                    if self.world.set_block(x, top_y + 1, z, CHEST) {
                        placed = Some(Vec3::new(x as f32 + 0.5, top_y as f32 + 1.0, z as f32 + 0.5));
                        break;
                    }
                }
                if let Some(pos) = placed {
                    let dx = pos.x - p.x;
                    let dz = pos.z - p.z;
                    let dir = items::compass_direction(dx, dz);
                    let dist = (dx * dx + dz * dz).sqrt();
                    self.toast = Some((format!("TREASURE CHEST ASHORE: {} {:.0}m", dir, dist), 3.4));
                    self.audio.play(Sfx::Pickup, Some(pos));
                    self.beach_chest_cd = 420.0 + self.mob_rng.f32() * 480.0;
                } else {
                    self.beach_chest_cd = 20.0;
                }
            }
        }

        // ---- village festival: fireworks at night above a nearby village ----
        if self.festival_left > 0.0 {
            self.festival_left -= dt;
            self.festival_burst_timer -= dt;
            if self.festival_burst_timer <= 0.0 {
                self.festival_burst_timer = 0.42;
                let c = self.festival_center;
                let bx = c.x + (self.mob_rng.f32() - 0.5) * 14.0;
                let bz = c.z + (self.mob_rng.f32() - 0.5) * 14.0;
                let by = c.y + 10.0 + self.mob_rng.f32() * 9.0;
                let palette: [[f32; 3]; 5] = [
                    [1.0, 0.45, 0.65],
                    [1.0, 0.82, 0.3],
                    [0.4, 0.85, 1.0],
                    [0.55, 0.95, 0.4],
                    [1.0, 0.4, 0.3],
                ];
                let col = palette[((self.mob_rng.f32() * 5.0) as usize) % 5];
                for _ in 0..26 {
                    let a = self.mob_rng.f32() * std::f32::consts::TAU;
                    let el = (self.mob_rng.f32() - 0.5) * std::f32::consts::PI;
                    let speed = 2.4 + self.mob_rng.f32() * 3.8;
                    let life = 0.8 + self.mob_rng.f32() * 0.7;
                    self.particles.push(Particle {
                        pos: Vec3::new(bx, by, bz),
                        vel: Vec3::new(a.cos() * el.cos() * speed, el.sin() * speed, a.sin() * el.cos() * speed),
                        life,
                        max_life: life,
                        color: [col[0], col[1], col[2], 1.0],
                        gravity: 3.2,
                    });
                }
                self.audio.play(Sfx::Craft, Some(Vec3::new(bx, by, bz)));
                let pct = self.audio.settings().graphics_particles() as usize;
                if pct > 0 {
                    let cap = (400 * pct / 100).max(20);
                    if self.particles.len() > cap {
                        let excess = self.particles.len() - cap;
                        self.particles.drain(0..excess);
                    }
                }
            }
        } else if self.festival_cd > 0.0 {
            self.festival_cd -= dt;
            if self.festival_cd <= 0.0 {
                let night = self.world.daylight() < 0.3;
                let near = self
                    .villagers
                    .iter()
                    .find(|v| v.center.distance(self.player.pos) < 48.0)
                    .map(|v| v.center);
                if night && near.is_some() {
                    self.festival_left = 8.0;
                    self.festival_burst_timer = 0.0;
                    self.festival_center = near.unwrap();
                    self.toast = Some(("FESTIVAL IN THE VILLAGE!".into(), 2.8));
                    self.audio.play(Sfx::VillagerAmbient, Some(self.festival_center));
                    self.festival_cd = 600.0 + self.mob_rng.f32() * 600.0;
                } else {
                    self.festival_cd = 12.0;
                }
            }
        }
    }

    fn spawn_caravan_near_player(&mut self) -> bool {
        let p = self.player.pos;
        for attempt in 0..14 {
            let ang = (attempt as f32 * 2.399 + self.mob_rng.f32() * 0.8) % std::f32::consts::TAU;
            let dist = 14.0 + self.mob_rng.f32() * 12.0;
            let x = (p.x + ang.cos() * dist).floor() as i32;
            let z = (p.z + ang.sin() * dist).floor() as i32;
            if !self.world.is_loaded(x, z) {
                continue;
            }
            let col = self.world.column_info(x, z);
            if matches!(
                col.biome,
                crate::world::Biome::Ocean | crate::world::Biome::FrozenOcean | crate::world::Biome::Beach
            ) || col.height <= crate::world::SEA_LEVEL + 1
            {
                continue;
            }
            let pos = Vec3::new(x as f32 + 0.5, col.height as f32 + 1.02, z as f32 + 0.5);
            let dirang = self.mob_rng.f32() * std::f32::consts::TAU;
            let dir = Vec3::new(dirang.cos(), 0.0, dirang.sin());
            self.caravan = Some(Caravan {
                pos,
                dir,
                yaw: dir.x.atan2(dir.z),
                phase: 0.0,
                life: 260.0,
            });
            self.caravan_offers = vec![
                (ItemStack::new(items::ITEM_WHEAT, 6), ItemStack::new(items::ITEM_BREAD, 3), 4),
                (ItemStack::new(items::ITEM_IRON_INGOT, 8), ItemStack::new(items::ITEM_STEEL_INGOT, 2), 3),
                (ItemStack::new(items::ITEM_GOLD_INGOT, 3), ItemStack::new(items::ITEM_DIAMOND, 1), 2),
                (ItemStack::new(items::ITEM_GOLD_INGOT, 4), ItemStack::new(items::ITEM_SAPPHIRE, 2), 2),
                (ItemStack::new(items::ITEM_IRON_INGOT, 10), ItemStack::new(items::ITEM_MINECART, 1), 1),
            ];
            self.caravan_timer = 900.0 + self.mob_rng.f32() * 600.0;
            self.toast = Some(("A WANDERING CARAVAN APPROACHES".into(), 3.0));
            self.audio.play(Sfx::VillagerAmbient, Some(pos));
            return true;
        }
        false
    }

    fn meteor_impact(&mut self, pos: Vec3) {
        let cx = pos.x.floor() as i32;
        let cy = pos.y.floor() as i32;
        let cz = pos.z.floor() as i32;
        for dy in -2..=2i32 {
            for dz in -3..=3i32 {
                for dx in -3..=3i32 {
                    let d2 = dx * dx + dy * dy * 2 + dz * dz;
                    if d2 > 9 {
                        continue;
                    }
                    let (x, y, z) = (cx + dx, cy + dy, cz + dz);
                    if y <= 1 || y >= crate::world::WORLD_HEIGHT as i32 {
                        continue;
                    }
                    let cur = self.world.get_block(x, y, z);
                    if cur == AIR || cur == BEDROCK || cur == CHEST || cur == SPAWNER {
                        continue;
                    }
                    let keep = self.mob_rng.f32() < 0.10 && d2 > 4;
                    self.world.set_block(x, y, z, if keep { OBSIDIAN } else { AIR });
                }
            }
        }
        let drop_pos = Vec3::new(cx as f32 + 0.5, cy as f32 + 1.0, cz as f32 + 0.5);
        let n = (1.0 + self.mob_rng.f32() * 3.0).floor().min(3.0) as u8;
        self.scatter_item(drop_pos, ItemStack::new(items::ITEM_METEOR_SHARD, n.max(1)));
        self.spawn_particles_at(drop_pos, atlas::t::AMETHYST_BLOCK, 28);
        self.audio.play(Sfx::Explosion, Some(drop_pos));
        if self.player.pos.distance(drop_pos) < 5.0 {
            self.player.damage(4.0);
            let away = (self.player.pos - drop_pos).normalize_or_zero();
            self.player.vel += away * 6.0 + Vec3::new(0.0, 4.0, 0.0);
        }
        self.toast = Some(("METEOR IMPACT!".into(), 1.8));
    }

    fn spawn_raid_wave(&mut self, center: Vec3, wave: u32) {
        let n = 2 + wave;
        for i in 0..n {
            let ang = i as f32 * 2.1 + wave as f32 * 0.9;
            let dist = 12.0 + (i % 3) as f32 * 3.0;
            let x = (center.x + ang.cos() * dist).floor() as i32;
            let z = (center.z + ang.sin() * dist).floor() as i32;
            if !self.world.is_loaded(x, z) {
                continue;
            }
            if let Some(top) = self.world.highest_solid(x, z) {
                let kind = if i == 0 && wave == 2 { mobs::MobKind::Zombie } else { mobs::MobKind::Raider };
                let mut m = mobs::Mob::new(kind, Vec3::new(x as f32 + 0.5, top as f32 + 1.02, z as f32 + 0.5));
                m.yaw = ang + std::f32::consts::PI;
                self.mobs.push(m);
            }
        }
    }

    fn find_water_target(&self, eye: Vec3, dir: Vec3) -> Option<Vec3> {
        let mut t = 0.8f32;
        while t <= 28.0 {
            let p = eye + dir * t;
            let (bx, by, bz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
            if !self.world.is_loaded(bx, bz) {
                return None;
            }
            let b = self.world.get_block(bx, by, bz);
            if b == WATER {
                return Some(Vec3::new(p.x.floor() as f32 + 0.5, by as f32 + 0.88, p.z.floor() as f32 + 0.5));
            }
            if b != AIR && !is_plant(b) && b != FALLING_WATER {
                return None;
            }
            t += 0.25;
        }
        None
    }

    fn roll_fishing_loot(&mut self) -> (u16, u8) {
        let mut bonus = 0.0;
        if self.player.inv.has_accessory(items::ITEM_AMULET_PEARL) {
            bonus += 0.06;
        }
        if self.frenzy_left > 0.0 {
            bonus += 0.12;
        }
        let r = self.mob_rng.f32() + bonus;
        if r < 0.55 {
            (items::ITEM_RAW_FISH, 1)
        } else if r < 0.70 {
            (items::ITEM_COOKED_FISH, 1)
        } else if r < 0.82 {
            (items::ITEM_TROPICAL_FISH, 1)
        } else if r < 0.91 {
            (items::ITEM_RAW_LOBSTER, 1)
        } else if r < 0.95 {
            (items::ITEM_GOLDEN_FISH, 1)
        } else if self.mob_rng.f32() < 0.28 {
            (items::ITEM_TREASURE_MAP, 1)
        } else {
            let treasure = [
                items::ITEM_IRON_INGOT,
                items::ITEM_GOLD_INGOT,
                items::ITEM_STRING,
                items::ITEM_BONE,
                items::ITEM_AMETHYST_SHARD,
                items::ITEM_PEARL,
                items::ITEM_DIAMOND,
            ];
            let i = (self.mob_rng.f32() * treasure.len() as f32) as usize % treasure.len();
            (treasure[i], 1)
        }
    }

    fn roll_net_catch(&mut self) -> (u16, u8) {
        let r = self.mob_rng.f32();
        let item = if r < 0.58 {
            items::ITEM_RAW_FISH
        } else if r < 0.78 {
            items::ITEM_TROPICAL_FISH
        } else if r < 0.92 {
            items::ITEM_RAW_LOBSTER
        } else {
            items::ITEM_COOKED_FISH
        };
        let count = if self.mob_rng.f32() < 0.35 { 2 } else { 1 };
        (item, count)
    }

    fn use_fishing_net(&mut self, eye: Vec3, dir: Vec3, creative: bool) {
        let Some(bob) = self.find_water_target(eye, dir) else {
            self.toast = Some(("AIM AT WATER".into(), 1.2));
            self.audio.play(Sfx::CraftFail, None);
            self.place_cooldown = 0.35;
            return;
        };
        let (item, count) = self.roll_net_catch();
        self.give_or_drop(ItemStack::new(item, count));
        self.add_xp(2.0);
        if matches!(item, items::ITEM_RAW_FISH | items::ITEM_TROPICAL_FISH | items::ITEM_RAW_LOBSTER | items::ITEM_COOKED_FISH) {
            self.ach("fishing");
        }
        self.toast = Some((format!("NET CAUGHT {}x {}", count, items::item_props(item).name), 1.6));
        self.audio.play(Sfx::Splash, Some(bob));
        self.spawn_particles_at(bob, atlas::t::WATER, 8);
        if !creative {
            let i = self.player.selected.min(8);
            let mut broke = false;
            if let Some(st) = self.player.inv.slots[i].as_mut() {
                if st.id == items::ITEM_FISHING_NET {
                    if items::wears_down(st) {
                        st.dur = st.dur.saturating_sub(1);
                    }
                    if st.dur == 0 {
                        broke = true;
                    }
                }
            }
            if broke {
                self.player.inv.slots[i] = None;
                self.toast = Some(("NET BROKE".into(), 1.5));
                self.audio.play(Sfx::ToolBreak, None);
            }
        }
        self.place_cooldown = 0.6;
    }

    fn use_treasure_map(&mut self, creative: bool) {
        if self.world.dimension != Dimension::Overworld {
            self.toast = Some(("THE MAP MEANS NOTHING HERE".into(), 1.6));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        let p = self.player.pos;
        let (px, pz) = (p.x.floor() as i32, p.z.floor() as i32);
        let mut found: Option<(i32, i32, i32)> = None;
        'scan: for r in (12..=140i32).step_by(8) {
            for k in 0..16u32 {
                let ang = k as f32 * std::f32::consts::TAU / 16.0 + r as f32 * 0.13;
                let x = px + (ang.cos() * r as f32) as i32;
                let z = pz + (ang.sin() * r as f32) as i32;
                if !self.world.is_loaded(x, z) {
                    continue;
                }
                let col = self.world.column_info(x, z);
                if col.biome != crate::world::Biome::Beach || col.height < crate::world::SEA_LEVEL || col.height > crate::world::SEA_LEVEL + 4 {
                    continue;
                }
                let h = col.height;
                let surf = self.world.get_block(x, h, z);
                if !matches!(surf, SAND | GRAVEL) || self.world.get_block(x, h + 1, z) != AIR {
                    continue;
                }
                found = Some((x, h, z));
                break 'scan;
            }
        }
        let Some((x, h, z)) = found else {
            self.toast = Some(("NO BEACH TREASURE NEARBY".into(), 1.8));
            self.audio.play(Sfx::CraftFail, None);
            return;
        };
        self.world.ensure_chunk(x >> 4, z >> 4);
        if self.world.set_block(x, h, z, CHEST) {
            if self.world.get_block(x, h + 1, z) == AIR && self.world.set_block(x, h + 1, z, SAND) {}
            self.net_block_changed(x, h, z, CHEST);
            self.net_block_changed(x, h + 1, z, SAND);
            let c = Vec3::new(x as f32 + 0.5, h as f32 + 1.5, z as f32 + 0.5);
            self.spawn_particles_at(c, atlas::t::GOLD_BLOCK, 12);
        }
        let dx = x as f32 - p.x;
        let dz = z as f32 - p.z;
        let dir = items::compass_direction(dx, dz);
        let dist = (dx * dx + dz * dz).sqrt();
        self.toast = Some((format!("TREASURE MAP: {} {:.0}m - DIG ON THE BEACH", dir, dist), 3.2));
        self.audio.play(Sfx::UiOpen, None);
        self.ach("treasure");
        if !creative {
            self.consume_held(1);
        }
        self.place_cooldown = 0.4;
    }

    fn use_recall_pearl(&mut self, creative: bool) {
        if self.world.dimension != Dimension::Overworld {
            self.toast = Some(("CANNOT RECALL HERE".into(), 1.4));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        let sx = self.player.spawn.x.floor() as i32;
        let sz = self.player.spawn.z.floor() as i32;
        self.world.ensure_chunk(sx >> 4, sz >> 4);
        let h = self.world.column_info(sx, sz).height;
        let old = self.player.pos;
        self.player.pos = Vec3::new(sx as f32 + 0.5, h as f32 + 1.05, sz as f32 + 0.5);
        self.player.vel = Vec3::ZERO;
        self.player.fall_distance = 0.0;
        if !creative {
            self.consume_held(1);
        }
        self.spawn_particles_at(old + Vec3::new(0.0, 1.0, 0.0), atlas::t::END_PORTAL, 16);
        self.spawn_particles_at(self.player.pos + Vec3::new(0.0, 1.0, 0.0), atlas::t::END_PORTAL, 16);
        self.audio.play(Sfx::UiOpen, None);
        self.toast = Some(("RECALLED TO SPAWN".into(), 1.8));
    }

    fn use_healing_salve(&mut self, creative: bool) {
        if self.player.health >= self.player.max_health - 0.01 {
            self.toast = Some(("FULL HEALTH".into(), 1.2));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        self.player.health = (self.player.health + 6.0).min(self.player.max_health);
        if !creative {
            self.consume_held(1);
        }
        self.spawn_particles_at(self.player.pos + Vec3::new(0.0, 1.0, 0.0), atlas::t::CAVE_MOSS, 14);
        self.audio.play(Sfx::Eat, None);
        self.toast = Some(("SALVE APPLIED".into(), 1.4));
    }

    fn use_cloud_feather(&mut self, creative: bool) {
        self.player.vel.y = self.player.vel.y.max(12.0);
        self.player.fall_distance = 0.0;
        if !creative {
            self.consume_held(1);
        }
        self.spawn_particles_at(self.player.pos + Vec3::new(0.0, 0.2, 0.0), atlas::t::WOOL_WHITE, 14);
        self.audio.play(Sfx::UiOpen, None);
        self.toast = Some(("CLOUD BOOST!".into(), 1.4));
    }

    fn smoke_burst(&mut self, center: Vec3) {
        for _ in 0..46 {
            let a = self.mob_rng.f32() * std::f32::consts::TAU;
            let el = (self.mob_rng.f32() - 0.5) * std::f32::consts::PI;
            let speed = 0.8 + self.mob_rng.f32() * 2.6;
            let life = 1.2 + self.mob_rng.f32() * 1.2;
            let j = 0.55 + self.mob_rng.f32() * 0.25;
            self.particles.push(Particle {
                pos: center,
                vel: Vec3::new(a.cos() * el.cos() * speed, el.sin() * speed + 0.5, a.sin() * el.cos() * speed),
                life,
                max_life: life,
                color: [0.5 * j, 0.5 * j, 0.55 * j, 1.0],
                gravity: -0.3,
            });
        }
        for m in self.mobs.iter_mut() {
            if m.health > 0.0 && m.pos.distance(center) < 7.0 {
                let away = (m.pos - center).normalize_or_zero();
                m.vel += away * 2.0;
                m.attack_cooldown = m.attack_cooldown.max(3.0);
                m.fuse = 0.0;
            }
        }
        self.audio.play(Sfx::CreeperHiss, Some(center));
    }

    fn throw_item(&mut self, id: u16, creative: bool) {
        let (kind, speed, life) = match id {
            items::ITEM_THROWING_KNIFE => (ThrownKind::Knife, 28.0, 3.5),
            items::ITEM_THROWING_AXE => (ThrownKind::Axe, 22.0, 3.5),
            items::ITEM_SMOKE_BOMB => (ThrownKind::Smoke, 16.0, 1.6),
            items::ITEM_TRIDENT => (ThrownKind::Trident, 30.0, 2.2),
            items::ITEM_BOOMERANG => (ThrownKind::Boomerang, 18.0, 1.8),
            _ => (ThrownKind::Bomb, 16.0, 2.2),
        };
        let reusable = matches!(kind, ThrownKind::Trident | ThrownKind::Boomerang);
        let dir = self.player.forward();
        let eye = self.player.eye();
        self.thrown.push(ThrownItem {
            pos: eye + dir * 0.6,
            vel: dir * speed + Vec3::new(0.0, if reusable { 0.6 } else { 1.2 }, 0.0),
            kind,
            life,
            trail: 0.0,
        });
        if !creative {
            if reusable {
                // returning weapons stay in the hand and wear down instead
                let i = self.player.selected.min(8);
                let mut broke = false;
                if let Some(st) = self.player.inv.slots[i].as_mut() {
                    if items::wears_down(st) {
                        st.dur = st.dur.saturating_sub(1);
                    }
                    if st.dur == 0 {
                        broke = true;
                    }
                }
                if broke {
                    self.player.inv.slots[i] = None;
                    self.toast = Some(("WEAPON BROKE".into(), 1.5));
                    self.audio.play(Sfx::ToolBreak, None);
                }
            } else {
                self.consume_held(1);
            }
        }
        self.audio.play(Sfx::BowShoot, None);
        self.place_cooldown = 0.3;
    }

    fn throw_hit(&mut self, center: Vec3, dmg: f32, kb: f32) {
        let mut hit_any = false;
        for m in self.mobs.iter_mut() {
            if m.health <= 0.0 || m.tamed {
                continue;
            }
            let c = m.pos + Vec3::new(0.0, m.kind.height() * 0.5, 0.0);
            if c.distance(center) < 1.1 + m.kind.half_width() {
                m.health -= dmg;
                m.hurt_timer = 0.35;
                let away = (c - center).normalize_or_zero();
                m.vel += away * kb + Vec3::new(0.0, 2.0, 0.0);
                hit_any = true;
            }
        }
        if hit_any {
            self.audio.play(Sfx::ArrowHit, Some(center));
        }
        self.spawn_particles_at(center, atlas::t::IRON_INGOT, 6);
    }

    fn bomb_explode(&mut self, center: Vec3) {
        self.spell_explode(center, 4.0, 12.0, true);
        let (cx, cy, cz) = (center.x.floor() as i32, center.y.floor() as i32, center.z.floor() as i32);
        for dy in -2..=2i32 {
            for dz in -2..=2i32 {
                for dx in -2..=2i32 {
                    if dx * dx + dy * dy + dz * dz > 6 {
                        continue;
                    }
                    let (x, y, z) = (cx + dx, cy + dy, cz + dz);
                    let b = self.world.get_block(x, y, z);
                    if b == AIR || is_liquid(b) {
                        continue;
                    }
                    if matches!(
                        b,
                        BEDROCK | OBSIDIAN | CHEST | FURNACE | CRAFTING_TABLE | SPAWNER | END_PORTAL_FRAME | NETHER_PORTAL | END_PORTAL | AETHER_PORTAL
                    ) {
                        continue;
                    }
                    if self.world.set_block(x, y, z, AIR) {
                        self.net_block_changed(x, y, z, AIR);
                    }
                }
            }
        }
    }

    fn update_thrown(&mut self, dt: f32) {
        let mut i = 0;
        while i < self.thrown.len() {
            let (pos, vel, kind, mut life, mut trail) = {
                let t = &self.thrown[i];
                (t.pos, t.vel, t.kind, t.life, t.trail)
            };
            let gravity = match kind {
                ThrownKind::Bomb => 13.0,
                ThrownKind::Smoke => 7.0,
                ThrownKind::Trident => 8.0,
                ThrownKind::Boomerang => 4.0,
                _ => 9.0,
            };
            let mut nvel = Vec3::new(vel.x, vel.y - gravity * dt, vel.z);
            if kind == ThrownKind::Boomerang && life < 0.9 {
                // boomerang curves back toward the thrower in the second half of its flight
                let eye_home = self.player.pos + Vec3::new(0.0, 1.0, 0.0);
                let to = (eye_home - pos).normalize_or_zero();
                nvel += to * 36.0 * dt;
                if nvel.length() > 24.0 {
                    nvel = nvel.normalize() * 24.0;
                }
            }
            let steps = ((nvel.length() * dt) / 0.3).ceil().max(1.0) as usize;
            let step_dt = dt / steps as f32;
            let mut p = pos;
            let mut dead: Option<Vec3> = None;
            'step: for _ in 0..steps {
                let np = p + nvel * step_dt;
                let (bx, by, bz) = (np.x.floor() as i32, np.y.floor() as i32, np.z.floor() as i32);
                if is_solid(self.world.get_block(bx, by, bz)) {
                    dead = Some(p);
                    break 'step;
                }
                p = np;
                if kind == ThrownKind::Boomerang {
                    // boomerang pierces: damage each mob at most once per hurt flash
                    for m in self.mobs.iter_mut() {
                        if m.health <= 0.0 || m.tamed || m.hurt_timer > 0.0 {
                            continue;
                        }
                        let c = m.pos + Vec3::new(0.0, m.kind.height() * 0.5, 0.0);
                        if p.distance(c) < 0.75 + m.kind.half_width() {
                            m.health -= 6.0;
                            m.hurt_timer = 0.35;
                            let away = (c - p).normalize_or_zero();
                            m.vel += away * 3.0 + Vec3::new(0.0, 1.5, 0.0);
                        }
                    }
                } else {
                    for m in self.mobs.iter() {
                        if m.health <= 0.0 || m.tamed {
                            continue;
                        }
                        let c = m.pos + Vec3::new(0.0, m.kind.height() * 0.5, 0.0);
                        if p.distance(c) < 0.65 + m.kind.half_width() {
                            dead = Some(p);
                            break 'step;
                        }
                    }
                }
            }
            if let Some(h) = dead {
                match kind {
                    ThrownKind::Knife => self.throw_hit(h, 6.0, 3.0),
                    ThrownKind::Axe => self.throw_hit(h, 8.0, 5.0),
                    ThrownKind::Bomb => self.bomb_explode(h),
                    ThrownKind::Smoke => self.smoke_burst(h),
                    ThrownKind::Trident => {
                        self.throw_hit(h, 9.0, 4.0);
                        self.audio.play(Sfx::Thunder, Some(h));
                        self.spawn_particles_at(h, atlas::t::PRISMARINE, 6);
                    }
                    ThrownKind::Boomerang => {}
                }
                self.thrown.remove(i);
                continue;
            }
            life -= dt;
            if life <= 0.0 {
                if kind == ThrownKind::Bomb {
                    self.bomb_explode(p);
                } else if kind == ThrownKind::Smoke {
                    self.smoke_burst(p);
                }
                self.thrown.remove(i);
                continue;
            }
            trail -= dt;
            if trail <= 0.0 {
                trail = 0.04;
                let life_p = 0.3;
                let col = match kind {
                    ThrownKind::Knife => [0.9, 0.92, 0.96, 1.0],
                    ThrownKind::Axe => [0.7, 0.75, 0.82, 1.0],
                    ThrownKind::Bomb => [0.35, 0.35, 0.38, 1.0],
                    ThrownKind::Smoke => [0.5, 0.5, 0.55, 1.0],
                    ThrownKind::Trident => [0.55, 0.85, 0.95, 1.0],
                    ThrownKind::Boomerang => [0.85, 0.72, 0.48, 1.0],
                };
                self.particles.push(Particle {
                    pos: p,
                    vel: Vec3::new((self.mob_rng.f32() - 0.5) * 0.5, 0.2, (self.mob_rng.f32() - 0.5) * 0.5),
                    life: life_p,
                    max_life: life_p,
                    color: col,
                    gravity: 1.0,
                });
            }
            let t = &mut self.thrown[i];
            t.pos = p;
            t.vel = nvel;
            t.life = life;
            t.trail = trail;
            i += 1;
        }
    }

    fn use_grapple(&mut self) {
        if self.grapple_cd > 0.0 {
            return;
        }
        let eye = self.player.eye();
        let dir = self.player.forward();
        let Some(hit) = self.world.raycast(eye, dir, 32.0) else {
            self.toast = Some(("NO ANCHOR".into(), 1.2));
            self.audio.play(Sfx::CraftFail, None);
            return;
        };
        let anchor = Vec3::new(hit.block.x as f32 + 0.5, hit.block.y as f32 + 0.5, hit.block.z as f32 + 0.5);
        let from = self.player.pos + Vec3::new(0.0, 1.0, 0.0);
        let to = anchor - from;
        if to.length() > 1.5 {
            self.player.vel = to.normalize_or_zero() * 20.0 + Vec3::new(0.0, 4.0, 0.0);
            self.player.fall_distance = 0.0;
        }
        self.grapple_line = Some((eye, anchor, 0.35));
        self.grapple_cd = 0.9;
        self.audio.play(Sfx::BowShoot, Some(anchor));
        self.spawn_particles_at(anchor, atlas::t::ROPE_LADDER, 8);
        let i = self.player.selected.min(8);
        let mut broke = false;
        if let Some(s) = self.player.inv.slots[i].as_mut() {
            if s.id == items::ITEM_GRAPPLING_HOOK {
                if items::wears_down(s) {
                    s.dur = s.dur.saturating_sub(1);
                }
                if s.dur == 0 {
                    broke = true;
                }
            }
        }
        if broke {
            self.player.inv.slots[i] = None;
            self.toast = Some(("GRAPPLING HOOK BROKE".into(), 1.5));
        }
    }

    fn use_repair_kit(&mut self, creative: bool) {
        fn try_repair(slot: &mut Option<ItemStack>) -> Option<(u16, u16)> {
            if let Some(st) = slot {
                if items::is_durable_held(st.id) && st.dur > 0 {
                    let max = ItemStack::new(st.id, 1).dur;
                    if max > st.dur {
                        let add = 150.min(max - st.dur);
                        st.dur += add;
                        return Some((st.id, add));
                    }
                }
            }
            None
        }
        let mut repaired = None;
        for sl in self.player.inv.slots.iter_mut() {
            if let Some(r) = try_repair(sl) {
                repaired = Some(r);
                break;
            }
        }
        if repaired.is_none() {
            for sl in self.player.inv.armor.iter_mut() {
                if let Some(r) = try_repair(sl) {
                    repaired = Some(r);
                    break;
                }
            }
        }
        if let Some((id, add)) = repaired {
            if !creative {
                self.consume_held(1);
            }
            self.toast = Some((format!("REPAIRED {} (+{})", items::item_props(id).name, add), 1.8));
            self.audio.play(Sfx::Craft, None);
        } else {
            self.toast = Some(("NOTHING TO REPAIR".into(), 1.4));
            self.audio.play(Sfx::CraftFail, None);
        }
    }

    fn use_sleeping_bag(&mut self) {
        if self.world.dimension != Dimension::Overworld {
            self.toast = Some(("CANNOT SLEEP HERE".into(), 1.4));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        if self.world.daylight() >= 0.35 {
            self.toast = Some(("ONLY SLEEP AT NIGHT".into(), 1.4));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        let day = (self.world.time / DAY_LENGTH).floor();
        self.world.time = (day + 1.0) * DAY_LENGTH + 0.24 * DAY_LENGTH;
        self.toast = Some(("SLEPT UNTIL MORNING".into(), 2.0));
        self.audio.play(Sfx::Craft, None);
    }

    fn use_mana_potion(&mut self, creative: bool) {
        if self.player.mana >= crate::magic::MANA_MAX - 0.5 {
            self.toast = Some(("MANA FULL".into(), 1.2));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        self.player.mana = (self.player.mana + 50.0).min(crate::magic::MANA_MAX);
        if !creative {
            self.consume_held(1);
            self.give_or_drop(ItemStack::new(items::ITEM_EMPTY_BOTTLE, 1));
        }
        self.spawn_particles_at(self.player.eye() - Vec3::new(0.0, 0.5, 0.0), atlas::t::AMETHYST_BLOCK, 10);
        self.audio.play(Sfx::Eat, None);
        self.toast = Some(("MANA RESTORED".into(), 1.4));
    }

    fn use_scroll(&mut self, id: u16, creative: bool) {
        let (effect, secs) = match id {
            items::ITEM_SCROLL_SPEED => (items::EFFECT_SPEED, 45.0),
            items::ITEM_SCROLL_STRENGTH => (items::EFFECT_STRENGTH, 45.0),
            items::ITEM_SCROLL_NIGHT_VISION => (items::EFFECT_NIGHT_VISION, 60.0),
            items::ITEM_SCROLL_FIRE_RES => (items::EFFECT_FIRE_RES, 45.0),
            _ => (items::EFFECT_REGEN, 15.0),
        };
        self.player.add_effect(effect, secs);
        if !creative {
            self.consume_held(1);
        }
        let p = self.player.pos + Vec3::new(0.0, 1.0, 0.0);
        self.spawn_particles_at(p, atlas::t::AMETHYST_BLOCK, 14);
        self.audio.play(Sfx::UiOpen, None);
        self.toast = Some((format!("{} {}s", items::EFFECT_NAMES[effect], secs as i32), 1.6));
    }

    fn launch_firework(&mut self, creative: bool) {
        if !creative {
            self.consume_held(1);
        }
        let dir = self.player.forward();
        let center = self.player.eye() + dir * 4.0 + Vec3::new(0.0, 2.5, 0.0);
        let palette: [[f32; 3]; 6] = [
            [1.0, 0.45, 0.65],
            [1.0, 0.82, 0.3],
            [0.4, 0.85, 1.0],
            [0.55, 0.95, 0.4],
            [1.0, 0.4, 0.3],
            [0.8, 0.55, 1.0],
        ];
        let col = palette[((self.mob_rng.f32() * 6.0) as usize) % 6];
        for _ in 0..34 {
            let a = self.mob_rng.f32() * std::f32::consts::TAU;
            let el = (self.mob_rng.f32() - 0.5) * std::f32::consts::PI;
            let speed = 2.2 + self.mob_rng.f32() * 3.6;
            let life = 0.8 + self.mob_rng.f32() * 0.6;
            self.particles.push(Particle {
                pos: center,
                vel: Vec3::new(a.cos() * el.cos() * speed, el.sin() * speed, a.sin() * el.cos() * speed),
                life,
                max_life: life,
                color: [col[0], col[1], col[2], 1.0],
                gravity: 3.2,
            });
        }
        self.audio.play(Sfx::Craft, Some(center));
        self.place_cooldown = 0.4;
    }

    fn cast_spell(&mut self, spell: crate::magic::Spell) {
        use crate::magic::Spell;
        if self.spell_cooldown > 0.0 && self.player.mode != GameMode::Creative {
            return;
        }
        let cost = crate::magic::mana_cost(spell);
        if self.player.mode != GameMode::Creative {
            if self.player.mana < cost {
                self.toast = Some(("NOT ENOUGH MANA".into(), 1.4));
                self.audio.play(Sfx::CraftFail, None);
                self.spell_cooldown = 0.25;
                return;
            }
            self.player.mana -= cost;
        }
        self.spell_cooldown = crate::magic::cooldown(spell);
        let dir = self.player.forward();
        let eye = self.player.eye();
        match spell {
            Spell::Fireball => {
                self.spell_projectiles.push(SpellProjectile {
                    pos: eye + dir * 0.8,
                    vel: dir * 18.0,
                    spell,
                    life: 4.0,
                    trail: 0.0,
                });
                self.audio.play(Sfx::FireCrackle, Some(eye));
            }
            Spell::IceLance => {
                self.spell_projectiles.push(SpellProjectile {
                    pos: eye + dir * 0.8,
                    vel: dir * 30.0,
                    spell,
                    life: 2.5,
                    trail: 0.0,
                });
                self.audio.play(Sfx::Splash, Some(eye));
            }
            Spell::Heal => {
                self.player.health = (self.player.health + 8.0).min(self.player.max_health);
                for m in self.mobs.iter_mut() {
                    if m.tamed && m.health > 0.0 && m.pos.distance(self.player.pos) < 10.0 {
                        m.health = (m.health + 6.0).min(m.kind.max_health());
                    }
                }
                self.spawn_particles_at(self.player.pos + Vec3::new(0.0, 1.0, 0.0), atlas::t::CAVE_MOSS, 22);
                self.audio.play(Sfx::Craft, None);
                self.toast = Some(("HEALED".into(), 1.2));
            }
            Spell::Blink => {
                let mut dest: Option<Vec3> = None;
                for step in 1..=24 {
                    let t = step as f32 * 0.5;
                    let p = eye + dir * t;
                    let bx = p.x.floor() as i32;
                    let bz = p.z.floor() as i32;
                    if !self.world.is_loaded(bx, bz) {
                        break;
                    }
                    let fy = (p.y - 1.62).floor() as i32;
                    let b1 = self.world.get_block(bx, fy, bz);
                    let b2 = self.world.get_block(bx, fy + 1, bz);
                    if is_solid(b1) || is_solid(b2) || is_liquid(b1) || is_liquid(b2) {
                        break;
                    }
                    let ground = self.world.get_block(bx, fy - 1, bz);
                    let cand = Vec3::new(bx as f32 + 0.5, fy as f32, bz as f32 + 0.5);
                    if is_solid(ground) || dest.is_none() {
                        dest = Some(cand);
                    }
                }
                if let Some(d) = dest {
                    let old = self.player.pos;
                    self.player.pos = d;
                    self.player.vel = Vec3::ZERO;
                    self.player.fall_distance = 0.0;
                    self.spawn_particles_at(old + Vec3::new(0.0, 1.0, 0.0), atlas::t::END_PORTAL, 16);
                    self.spawn_particles_at(d + Vec3::new(0.0, 1.0, 0.0), atlas::t::END_PORTAL, 16);
                    self.audio.play(Sfx::UiOpen, None);
                } else {
                    self.toast = Some(("NO ROOM TO BLINK".into(), 1.2));
                    self.audio.play(Sfx::CraftFail, None);
                }
            }
        }
        self.ach("spell");
    }

    fn spell_explode(&mut self, center: Vec3, radius: f32, dmg: f32, fire: bool) {
        for m in self.mobs.iter_mut() {
            if m.health <= 0.0 || m.tamed {
                continue;
            }
            let c = m.pos + Vec3::new(0.0, m.kind.height() * 0.5, 0.0);
            let d = c.distance(center);
            if d < radius {
                let k = 1.0 - d / radius;
                m.health -= dmg * (0.55 + 0.45 * k);
                m.hurt_timer = 0.35;
                let away = (c - center).normalize_or_zero();
                m.vel += away * (4.0 + 5.0 * k) + Vec3::new(0.0, 3.0 * k, 0.0);
                if fire && m.health > 0.0 {
                    m.burning = m.burning.max(3.0);
                }
            }
        }
        let tile = if fire { atlas::t::LAVA } else { atlas::t::ICE };
        self.spawn_particles_at(center, tile, 26);
        // bright tinted burst
        let col = if fire { [1.0, 0.45, 0.15, 1.0] } else { [0.65, 0.9, 1.0, 1.0] };
        for _ in 0..24 {
            let a = self.mob_rng.f32() * std::f32::consts::TAU;
            let el = (self.mob_rng.f32() - 0.5) * std::f32::consts::PI;
            let speed = 2.0 + self.mob_rng.f32() * 4.0;
            let life = 0.55 + self.mob_rng.f32() * 0.5;
            self.particles.push(Particle {
                pos: center,
                vel: Vec3::new(a.cos() * el.cos() * speed, el.sin() * speed, a.sin() * el.cos() * speed),
                life,
                max_life: life,
                color: col,
                gravity: 4.0,
            });
        }
        self.audio.play(Sfx::Explosion, Some(center));
    }

    fn spell_frost(&mut self, center: Vec3) {
        self.spell_explode(center, 2.4, 7.5, false);
        // freeze nearby water into ice
        let (cx, cy, cz) = (center.x.floor() as i32, center.y.floor() as i32, center.z.floor() as i32);
        for dy in -1..=1i32 {
            for dz in -2..=2i32 {
                for dx in -2..=2i32 {
                    if dx * dx + dy * dy + dz * dz > 5 {
                        continue;
                    }
                    let (x, y, z) = (cx + dx, cy + dy, cz + dz);
                    if self.world.get_block(x, y, z) == WATER {
                        self.world.set_block(x, y, z, ICE);
                        self.net_block_changed(x, y, z, ICE);
                    }
                }
            }
        }
    }

    fn update_spell_projectiles(&mut self, dt: f32) {
        use crate::magic::Spell;
        let mut i = 0;
        while i < self.spell_projectiles.len() {
            let (pos, vel, spell, mut life, mut trail) = {
                let p = &self.spell_projectiles[i];
                (p.pos, p.vel, p.spell, p.life, p.trail)
            };
            let steps = ((vel.length() * dt) / 0.3).ceil().max(1.0) as usize;
            let step_dt = dt / steps as f32;
            let mut p = pos;
            let mut hit: Option<Vec3> = None;
            'step: for _ in 0..steps {
                let np = p + vel * step_dt;
                let bx = np.x.floor() as i32;
                let by = np.y.floor() as i32;
                let bz = np.z.floor() as i32;
                if is_solid(self.world.get_block(bx, by, bz)) {
                    hit = Some(p);
                    break 'step;
                }
                p = np;
                for m in self.mobs.iter() {
                    if m.health <= 0.0 || m.tamed {
                        continue;
                    }
                    let c = m.pos + Vec3::new(0.0, m.kind.height() * 0.5, 0.0);
                    if p.distance(c) < 0.7 + m.kind.half_width() {
                        hit = Some(p);
                        break 'step;
                    }
                }
            }
            if let Some(h) = hit {
                match spell {
                    Spell::Fireball => self.spell_explode(h, 3.4, 9.0, true),
                    Spell::IceLance => self.spell_frost(h),
                    _ => {}
                }
                self.spell_projectiles.remove(i);
                continue;
            }
            life -= dt;
            if life <= 0.0 {
                if spell == Spell::Fireball {
                    self.spell_explode(p, 2.6, 6.0, true);
                }
                self.spell_projectiles.remove(i);
                continue;
            }
            trail -= dt;
            if trail <= 0.0 {
                trail = 0.025;
                let (col, grav) = match spell {
                    Spell::Fireball => ([1.0, 0.52, 0.18, 1.0], -0.5),
                    _ => ([0.68, 0.9, 1.0, 1.0], -0.2),
                };
                let j = 0.8 + self.mob_rng.f32() * 0.4;
                self.particles.push(Particle {
                    pos: p + Vec3::new(
                        (self.mob_rng.f32() - 0.5) * 0.25,
                        (self.mob_rng.f32() - 0.5) * 0.25,
                        (self.mob_rng.f32() - 0.5) * 0.25,
                    ),
                    vel: Vec3::new((self.mob_rng.f32() - 0.5) * 1.2, 0.4, (self.mob_rng.f32() - 0.5) * 1.2),
                    life: 0.35,
                    max_life: 0.35,
                    color: [col[0] * j, col[1] * j, col[2] * j, 1.0],
                    gravity: grav,
                });
            }
            let pr = &mut self.spell_projectiles[i];
            pr.pos = p;
            pr.life = life;
            pr.trail = trail;
            i += 1;
        }
    }

    fn update_fishing(&mut self, dt: f32) {
        let Some(mut f) = self.fishing.take() else { return };
        let eye = self.player.eye();
        if f.cast_from.distance(eye) > 8.0 || f.bobber.distance(eye) > 30.0 {
            return;
        }
        f.cast_from = eye;
        if !f.biting {
            f.wait -= dt;
            if f.wait <= 0.0 {
                f.biting = true;
                f.window = 2.0;
                self.toast = Some(("A BITE! RIGHT CLICK TO REEL".into(), 1.8));
                self.audio.play(Sfx::Splash, Some(f.bobber));
            }
        } else {
            f.window -= dt;
            if f.window <= 0.0 {
                f.biting = false;
                f.wait = 2.0 + self.mob_rng.f32() * 4.0;
            }
        }
        if self.mob_rng.f32() < dt * 2.5 {
            let life = 0.4;
            let c = if f.biting { [0.9, 0.95, 1.0, 1.0] } else { [0.65, 0.82, 0.95, 1.0] };
            self.particles.push(Particle {
                pos: f.bobber + Vec3::new((self.mob_rng.f32() - 0.5) * 0.4, 0.02, (self.mob_rng.f32() - 0.5) * 0.4),
                vel: Vec3::new(0.0, 0.5, 0.0),
                life,
                max_life: life,
                color: c,
                gravity: -1.0,
            });
        }
        self.fishing = Some(f);
    }

    fn update_boat(&mut self, dt: f32, input: Input) {
        let Some(bi) = self.riding_boat else { return };
        if bi >= self.boats.len() {
            self.riding_boat = None;
            return;
        }
        if input.sneak {
            let p = self.boats[bi].pos;
            self.player.pos = p + Vec3::new(0.0, 1.05, 0.0);
            self.player.vel = Vec3::ZERO;
            self.riding_boat = None;
            return;
        }
        let f = self.player.forward();
        let fh = Vec3::new(f.x, 0.0, f.z).normalize_or_zero();
        let rh = self.player.right();
        let mut wish = Vec3::ZERO;
        if input.forward {
            wish += fh;
        }
        if input.back {
            wish -= fh;
        }
        if input.right {
            wish += rh;
        }
        if input.left {
            wish -= rh;
        }
        let speed = if self.boats[bi].sail { 7.8 } else { 4.8 };
        let want = wish.normalize_or_zero() * speed;
        let (cpos, cvel, cyaw) = {
            let b = &self.boats[bi];
            (b.pos, b.vel, b.yaw)
        };
        let k = 1.0 - (-4.5 * dt).exp();
        let nvel = Vec3::new(cvel.x + (want.x - cvel.x) * k, 0.0, cvel.z + (want.z - cvel.z) * k);
        let nx = cpos.x + nvel.x * dt;
        let nz = cpos.z + nvel.z * dt;
        let (bx, bz) = (nx.floor() as i32, nz.floor() as i32);
        let by = cpos.y.floor() as i32;
        let mut surface = None;
        for yy in [by, by - 1, by + 1] {
            if self.world.get_block(bx, yy, bz) == WATER {
                surface = Some(yy as f32 + 0.86);
                break;
            }
        }
        let (npos, nvel, nyaw) = if let Some(sy) = surface {
            let yaw = if nvel.length_squared() > 0.05 { nvel.x.atan2(nvel.z) } else { cyaw };
            (Vec3::new(nx, sy, nz), nvel, yaw)
        } else {
            (cpos, Vec3::ZERO, cyaw)
        };
        let b = &mut self.boats[bi];
        b.pos = npos;
        b.vel = nvel;
        b.yaw = nyaw;
        b.phase += dt * (1.0 + nvel.length() * 0.8);
        self.player.pos = npos + Vec3::new(0.0, 0.55, 0.0);
        self.player.vel = Vec3::ZERO;
        self.player.on_ground = true;
        self.player.fall_distance = 0.0;
    }

    fn update_riding_horse(&mut self, dt: f32, input: Input) {
        let Some(hi) = self.riding_horse else { return };
        if hi >= self.mobs.len() || self.mobs[hi].kind != mobs::MobKind::Horse || self.mobs[hi].health <= 0.0 {
            if let Some(m) = self.mobs.get_mut(hi) {
                m.ridden = false;
            }
            self.riding_horse = None;
            return;
        }
        if input.sneak {
            let p = self.mobs[hi].pos;
            self.mobs[hi].ridden = false;
            self.riding_horse = None;
            self.player.pos = p + Vec3::new(0.0, 1.1, 0.0);
            self.player.vel = Vec3::ZERO;
            return;
        }
        let f = self.player.forward();
        let fh = Vec3::new(f.x, 0.0, f.z).normalize_or_zero();
        let rh = self.player.right();
        let mut wish = Vec3::ZERO;
        if input.forward {
            wish += fh;
        }
        if input.back {
            wish -= fh;
        }
        if input.right {
            wish += rh;
        }
        if input.left {
            wish -= rh;
        }
        let want = wish.normalize_or_zero() * 6.5;
        let (mpos, mvel, mon_ground, myaw, mhealth) = {
            let m = &self.mobs[hi];
            (m.pos, m.vel, m.on_ground, m.yaw, m.health)
        };
        let k = 1.0 - (-6.0 * dt).exp();
        let mut vel = Vec3::new(mvel.x + (want.x - mvel.x) * k, mvel.y, mvel.z + (want.z - mvel.z) * k);
        if input.jump && mon_ground {
            vel.y = 8.6;
        }
        vel.y = (vel.y - 28.0 * dt).max(-50.0);
        let hw = self.mobs[hi].kind.half_width();
        let h = self.mobs[hi].kind.height();
        let mut pos = mpos;
        let mut on_ground = mon_ground;
        mobs::move_mob(&self.world, &mut pos, &mut vel, hw, h, dt, &mut on_ground, true);
        let hs = (vel.x * vel.x + vel.z * vel.z).sqrt();
        let yaw = if hs > 0.3 { vel.x.atan2(vel.z) } else { myaw };
        let m = &mut self.mobs[hi];
        m.pos = pos;
        m.vel = vel;
        m.on_ground = on_ground;
        m.yaw = yaw;
        m.walking = hs > 0.3;
        if m.walking {
            m.walk_phase += dt * (4.0 + hs * 1.8);
        }
        m.health = mhealth;
        self.player.pos = pos + Vec3::new(0.0, 1.35, 0.0);
        self.player.vel = Vec3::ZERO;
        self.player.on_ground = on_ground;
        self.player.fall_distance = 0.0;
    }

    fn update_minecart(&mut self, dt: f32, input: Input) {
        let Some(ci) = self.riding_cart else { return; };
        if ci >= self.minecarts.len() {
            self.riding_cart = None;
            return;
        }
        if input.sneak {
            let cpos = self.minecarts[ci].pos;
            self.player.pos = cpos + Vec3::new(0.0, 1.05, 0.0);
            self.player.vel = Vec3::ZERO;
            self.riding_cart = None;
            return;
        }
        let f = self.player.forward();
        let fh = Vec3::new(f.x, 0.0, f.z).normalize_or_zero();
        let rh = self.player.right();
        let mut wish = Vec3::ZERO;
        if input.forward { wish += fh; }
        if input.back { wish -= fh; }
        if input.right { wish += rh; }
        if input.left { wish -= rh; }
        let cardinal = if wish.length_squared() > 0.01 {
            let w = wish.normalize();
            if w.x.abs() >= w.z.abs() { Vec3::new(w.x.signum(), 0.0, 0.0) } else { Vec3::new(0.0, 0.0, w.z.signum()) }
        } else {
            Vec3::ZERO
        };
        let (cpos, cvel) = {
            let c = &self.minecarts[ci];
            (c.pos, c.vel)
        };
        let yaw = if cardinal != Vec3::ZERO { cardinal.x.atan2(cardinal.z) } else { self.minecarts[ci].yaw };
        let speed = if cardinal != Vec3::ZERO { 7.5 } else { 0.0 };
        let k = 1.0 - (-5.0 * dt).exp();
        let nvel = Vec3::new(
            cvel.x + (cardinal.x * speed - cvel.x) * k,
            0.0,
            cvel.z + (cardinal.z * speed - cvel.z) * k,
        );
        let nx = cpos.x + nvel.x * dt;
        let nz = cpos.z + nvel.z * dt;
        let bx = nx.floor() as i32;
        let bz = nz.floor() as i32;
        let by = cpos.y.floor() as i32;
        let mut rail_y = None;
        for ry in [by, by - 1, by + 1] {
            if self.world.get_block(bx, ry, bz) == RAILS {
                rail_y = Some(ry);
                break;
            }
        }
        let (npos, nvel) = if let Some(ry) = rail_y {
            (Vec3::new(nx, ry as f32 + 0.12, nz), nvel)
        } else {
            (cpos, Vec3::ZERO)
        };
        let c = &mut self.minecarts[ci];
        c.pos = npos;
        c.vel = nvel;
        c.yaw = yaw;
        self.player.pos = npos + Vec3::new(0.0, 0.55, 0.0);
        self.player.vel = Vec3::ZERO;
        self.player.on_ground = true;
        self.player.fall_distance = 0.0;
    }

    fn tamed_pet_count(&self) -> usize {
        self.mobs.iter().filter(|m| m.tamed && m.health > 0.0).count()
    }

    fn update_interaction(&mut self, dt: f32) {
        self.prev_jump = self.keys.contains(&KeyCode::Space);
        let eye = self.player.eye();
        let dir = self.player.forward();
        let hit = self.world.raycast(eye, dir, PLAYER_REACH);
        self.debug_target = hit.map(|h| (def(h.id).name.to_string(), h.block));
        let rclick = std::mem::take(&mut self.right_click_pressed);
        if rclick {
            self.hand_swing = 0.9;
        }
        let held = self.player.held();
        let creative = self.player.mode == GameMode::Creative;
        self.break_need_hint = None;
        self.mining_sfx_timer = (self.mining_sfx_timer - dt).max(0.0);

        // nearest mob under the crosshair
        let mut mob_hit: Option<(usize, f32)> = None;
        for (i, m) in self.mobs.iter().enumerate() {
            if let Some(t) = mobs::ray_mob(m, eye, dir, PLAYER_REACH + items::attack_reach_bonus(held)) {
                if mob_hit.map_or(true, |(_, bd)| t < bd) {
                    mob_hit = Some((i, t));
                }
            }
        }
        let mut villager_hit: Option<(usize, f32)> = None;
        for (i, v) in self.villagers.iter().enumerate() {
            if let Some(t) = villagers::ray_villager(v, eye, dir, PLAYER_REACH + items::attack_reach_bonus(held)) {
                if villager_hit.map_or(true, |(_, bd)| t < bd) {
                    villager_hit = Some((i, t));
                }
            }
        }
        let mut npc_hit: Option<(usize, f32)> = None;
        for (i, w) in self.wanderers.iter().enumerate() {
            let min = Vec3::new(w.pos.x - 0.35, w.pos.y, w.pos.z - 0.35);
            let max = Vec3::new(w.pos.x + 0.35, w.pos.y + 1.9, w.pos.z + 0.35);
            if let Some(t) = ray_aabb(eye, dir, min, max) {
                if t <= PLAYER_REACH && npc_hit.map_or(true, |(_, bd)| t < bd) {
                    npc_hit = Some((i, t));
                }
            }
        }
        // remote LAN players under the crosshair (PvP)
        let mut player_hit: Option<(usize, f32)> = None;
        for (i, p) in self.remote_players.iter().enumerate() {
            let min = Vec3::new(p.x - 0.32, p.y, p.z - 0.32);
            let max = Vec3::new(p.x + 0.32, p.y + 1.85, p.z + 0.32);
            if let Some(t) = ray_aabb(eye, dir, min, max) {
                if t <= PLAYER_REACH && player_hit.map_or(true, |(_, bd)| t < bd) {
                    player_hit = Some((i, t));
                }
            }
        }
        let player_dist = player_hit.map(|(_, t)| t).unwrap_or(f32::MAX);
        let npc_dist = npc_hit.map(|(_, t)| t).unwrap_or(f32::MAX);
        let block_dist = hit.map_or(f32::MAX, |h| h.dist);
        let mob_dist = mob_hit.map(|(_, t)| t).unwrap_or(f32::MAX);
        let villager_dist = villager_hit.map(|(_, t)| t).unwrap_or(f32::MAX);
        let mob_is_target = mob_hit.map_or(false, |(_, t)| t <= block_dist && t <= villager_dist && t <= player_dist && t <= npc_dist);
        let villager_is_target = villager_hit.map_or(false, |(_, t)| t <= block_dist && t <= mob_dist && t <= player_dist && t <= npc_dist);
        let player_is_target = player_hit.map_or(false, |(_, t)| t <= block_dist && t <= mob_dist && t <= villager_dist && t <= npc_dist);
        let npc_is_target = npc_hit.map_or(false, |(_, t)| t <= block_dist && t <= mob_dist && t <= villager_dist && t <= player_dist);
        self.debug_mob = if mob_is_target {
            mob_hit.map(|(i, t)| (self.mobs[i].kind.name().to_string(), self.mobs[i].health, t))
        } else if villager_is_target {
            villager_hit.map(|(i, t)| (format!("VILLAGER {}", self.villagers[i].profession.name()), self.villagers[i].health, t))
        } else if npc_is_target {
            npc_hit.map(|(i, t)| (self.wanderers[i].name().to_string(), 20.0, t))
        } else {
            None
        };

        // ---- right-click edge: trading, stations and eating ----
        let mut rclick_used = false;
        // bow: hold RMB to charge, release to fire an arrow
        self.bow_shot_cooldown = (self.bow_shot_cooldown - dt).max(0.0);
        let crossbow = held.map(|s| s.id == items::ITEM_CROSSBOW).unwrap_or(false);
        let holding_bow = held.map(|s| s.id == items::ITEM_BOW || s.id == items::ITEM_CROSSBOW).unwrap_or(false) && !creative;
        if holding_bow && self.mouse_right {
            if !self.bow_charging {
                self.bow_charging = true;
                self.bow_charge = 0.0;
            }
            self.bow_charge = (self.bow_charge + dt).min(1.0);
            rclick_used = true;
        } else if self.bow_charging {
            if self.bow_charge >= 0.2 && self.bow_shot_cooldown <= 0.0 {
                if self.player.inv.count(items::ITEM_ARROW) > 0 {
                    let charge = self.bow_charge;
                    let dir = self.player.forward();
                    let speed = if crossbow { 28.0 } else { 14.0 + 16.0 * charge };
                    let dmg = if crossbow { 9.0 } else { 2.0 + 6.0 * charge };
                    let origin = eye + dir * 0.45;
                    self.arrows.push(mobs::Arrow { pos: origin, vel: dir * speed, damage: dmg, life: 8.0, friendly: true });
                    self.player.inv.remove_item(items::ITEM_ARROW, 1);
                    let i = self.player.selected.min(8);
                    let mut broke = false;
                    if let Some(s) = self.player.inv.slots[i].as_mut() {
                        if (s.id == items::ITEM_BOW || s.id == items::ITEM_CROSSBOW) && s.dur > 0 {
                            if items::wears_down(s) {
                                s.dur -= 1;
                            }
                            if s.dur == 0 {
                                broke = true;
                            }
                        }
                    }
                    if broke {
                        self.player.inv.slots[i] = None;
                        self.audio.play(Sfx::ToolBreak, None);
                        self.toast = Some(("BOW BROKE".into(), 1.4));
                    }
                    self.audio.play(Sfx::BowShoot, None);
                    self.bow_shot_cooldown = 0.35;
                            self.hand_swing = 1.0;
                } else {
                    self.toast = Some(("NO ARROWS".into(), 1.2));
                    self.audio.play(Sfx::CraftFail, None);
                }
            }
            self.bow_charging = false;
            self.bow_charge = 0.0;
        }
        // staff spells and spellbook mana restore
        if rclick && !rclick_used {
            if let Some(st) = held {
                if let Some(spell) = crate::magic::staff_spell(st.id) {
                    self.cast_spell(spell);
                    rclick_used = true;
                } else if st.id == items::ITEM_SPELLBOOK {
                    if self.player.mana < crate::magic::MANA_MAX - 0.5 {
                        self.player.mana = (self.player.mana + 70.0).min(crate::magic::MANA_MAX);
                        if !creative {
                            self.consume_held(1);
                        }
                        self.toast = Some(("MANA RESTORED".into(), 1.5));
                        self.audio.play(Sfx::Eat, None);
                        self.spawn_particles_at(self.player.eye() - Vec3::new(0.0, 0.5, 0.0), atlas::t::AMETHYST_BLOCK, 12);
                    } else {
                        self.toast = Some(("MANA FULL".into(), 1.2));
                        self.audio.play(Sfx::CraftFail, None);
                    }
                    rclick_used = true;
                }
            }
        }
        // batch-3 utility items: grapple, repair, sleep, mana potion, scrolls, firework, throwables
        if rclick && !rclick_used {
            if let Some(st) = held {
                match st.id {
                    items::ITEM_GRAPPLING_HOOK => {
                        self.use_grapple();
                        rclick_used = true;
                    }
                    items::ITEM_REPAIR_KIT => {
                        self.use_repair_kit(creative);
                        rclick_used = true;
                    }
                    items::ITEM_SLEEPING_BAG => {
                        self.use_sleeping_bag();
                        rclick_used = true;
                    }
                    items::ITEM_MANA_POTION => {
                        self.use_mana_potion(creative);
                        rclick_used = true;
                    }
                    items::ITEM_SCROLL_SPEED
                    | items::ITEM_SCROLL_STRENGTH
                    | items::ITEM_SCROLL_NIGHT_VISION
                    | items::ITEM_SCROLL_FIRE_RES
                    | items::ITEM_SCROLL_REGEN => {
                        self.use_scroll(st.id, creative);
                        rclick_used = true;
                    }
                    items::ITEM_FIREWORK => {
                        self.launch_firework(creative);
                        rclick_used = true;
                    }
                    items::ITEM_THROWING_KNIFE | items::ITEM_THROWING_AXE | items::ITEM_BOMB | items::ITEM_SMOKE_BOMB => {
                        self.throw_item(st.id, creative);
                        rclick_used = true;
                    }
                    items::ITEM_TRIDENT | items::ITEM_BOOMERANG => {
                        self.throw_item(st.id, creative);
                        rclick_used = true;
                    }
                    items::ITEM_RECALL_PEARL => {
                        self.use_recall_pearl(creative);
                        rclick_used = true;
                    }
                    items::ITEM_HEALING_SALVE => {
                        self.use_healing_salve(creative);
                        rclick_used = true;
                    }
                    items::ITEM_CRAFTING_KIT => {
                        self.open_inventory(InvUi::Survival { table: true });
                        self.audio.play(Sfx::OpenStation(CRAFTING_TABLE), None);
                        rclick_used = true;
                    }
                    items::ITEM_CLOUD_FEATHER => {
                        self.use_cloud_feather(creative);
                        rclick_used = true;
                    }
                    items::ITEM_TREASURE_MAP => {
                        self.use_treasure_map(creative);
                        rclick_used = true;
                    }
                    _ => {}
                }
            }
        }
        // minecart: place/ride on rails
        if rclick && !rclick_used {
            if let Some(h) = hit {
                let target = h.block + h.normal;
                let rail_cell = if h.id == RAILS {
                    Some(h.block)
                } else if self.world.get_block(target.x, target.y, target.z) == RAILS {
                    Some(target)
                } else {
                    None
                };
                if let Some(rc) = rail_cell {
                    let c = Vec3::new(rc.x as f32 + 0.5, rc.y as f32 + 0.12, rc.z as f32 + 0.5);
                    if let Some(i) = self.minecarts.iter().position(|m| m.pos.distance(c) < 1.4) {
                        self.riding_cart = Some(i);
                        self.audio.play(Sfx::UiClick, Some(c));
                        rclick_used = true;
                    } else if held.map_or(false, |s| s.id == items::ITEM_MINECART) {
                        self.minecarts.push(Minecart { pos: c, vel: Vec3::ZERO, yaw: 0.0 });
                        let i = self.minecarts.len() - 1;
                        if !creative { self.consume_held(1); }
                        self.riding_cart = Some(i);
                        self.audio.play(Sfx::UiClick, Some(c));
                        rclick_used = true;
                    }
                }
            }
        }
        // Golem Idol summons the Ancient Golem boss
        if rclick && !rclick_used && held.map_or(false, |s| s.id == items::ITEM_GOLEM_IDOL) {
            if self.mobs.iter().any(|m| m.kind == mobs::MobKind::AncientGolem && m.health > 0.0) {
                self.toast = Some(("AN ANCIENT GOLEM ALREADY ROAMS".into(), 1.8));
                self.audio.play(Sfx::CraftFail, None);
                rclick_used = true;
            } else {
                let f = self.player.forward();
                let fh = Vec3::new(f.x, 0.0, f.z).normalize_or_zero();
                let sx = (self.player.pos.x + fh.x * 4.0).floor() as i32;
                let sz = (self.player.pos.z + fh.z * 4.0).floor() as i32;
                if self.world.is_loaded(sx, sz) {
                    if let Some(top) = self.world.highest_solid(sx, sz) {
                        let pos = Vec3::new(sx as f32 + 0.5, top as f32 + 1.02, sz as f32 + 0.5);
                        let mut g = mobs::Mob::new(mobs::MobKind::AncientGolem, pos);
                        g.yaw = self.player.yaw + std::f32::consts::PI;
                        self.mobs.push(g);
                        if !creative { self.consume_held(1); }
                        self.spawn_particles_at(pos + Vec3::new(0.0, 1.2, 0.0), atlas::t::GOLEM_SKIN, 24);
                        self.audio.play(Sfx::MobAmbient(mobs::MobKind::AncientGolem), Some(pos));
                        self.toast = Some(("ANCIENT GOLEM AWAKENED!".into(), 2.5));
                        rclick_used = true;
                    }
                }
            }
        }
        // fishing net: scoop a quick catch out of water (limited durability, no treasure)
        if rclick && !rclick_used && held.map_or(false, |s| s.id == items::ITEM_FISHING_NET) {
            self.use_fishing_net(eye, dir, creative);
            rclick_used = true;
        }
        // fishing rod: cast into water, then reel on the bite
        if rclick && !rclick_used && held.map_or(false, |s| s.id == items::ITEM_FISHING_ROD) && !creative {
            if let Some(f) = self.fishing.take() {
                if f.biting && f.window > 0.0 {
                    let (item, count) = self.roll_fishing_loot();
                    self.give_or_drop(ItemStack::new(item, count));
                    self.add_xp(3.0);
                    self.toast = Some((format!("CAUGHT {}", items::item_props(item).name), 1.8));
                    self.audio.play(Sfx::Splash, Some(f.bobber));
                    if matches!(item, items::ITEM_RAW_FISH | items::ITEM_COOKED_FISH | items::ITEM_GOLDEN_FISH | items::ITEM_TROPICAL_FISH | items::ITEM_RAW_LOBSTER) {
                        self.ach("fishing");
                    }
                    let i = self.player.selected.min(8);
                    let mut broke = false;
                    if let Some(s) = self.player.inv.slots[i].as_mut() {
                        if s.id == items::ITEM_FISHING_ROD {
                            if items::wears_down(s) {
                                s.dur = s.dur.saturating_sub(1);
                            }
                            if s.dur == 0 {
                                broke = true;
                            }
                        }
                    }
                    if broke {
                        self.player.inv.slots[i] = None;
                        self.toast = Some(("ROD BROKE".into(), 1.5));
                    }
                } else {
                    self.toast = Some(("REELED IN".into(), 1.0));
                }
                self.audio.play(Sfx::UiClick, None);
                rclick_used = true;
            } else if let Some(bob) = self.find_water_target(eye, dir) {
                let mut wait = 2.0 + self.mob_rng.f32() * 4.0;
                if self.player.inv.count(items::ITEM_FISH_BAIT) > 0 {
                    self.player.inv.remove_item(items::ITEM_FISH_BAIT, 1);
                    wait *= 0.45;
                }
                if self.player.inv.has_accessory(items::ITEM_AMULET_PEARL) {
                    wait *= 0.65;
                }
                if self.frenzy_left > 0.0 {
                    wait *= 0.6;
                }
                self.fishing = Some(FishingState {
                    bobber: bob,
                    wait,
                    window: 0.0,
                    biting: false,
                    cast_from: eye,
                });
                self.audio.play(Sfx::Splash, Some(bob));
                rclick_used = true;
            } else {
                self.toast = Some(("AIM AT WATER".into(), 1.2));
                self.audio.play(Sfx::CraftFail, None);
                rclick_used = true;
            }
        }
        // boat / sailboat: place on water (mounts right away) or board a nearby boat
        if rclick && !rclick_used && held.map_or(false, |s| matches!(s.id, items::ITEM_BOAT | items::ITEM_SAILBOAT)) && !creative {
            if let Some(bob) = self.find_water_target(eye, dir) {
                let sail = held.map_or(false, |s| s.id == items::ITEM_SAILBOAT);
                self.boats.push(Boat { pos: bob, vel: Vec3::ZERO, yaw: self.player.yaw, phase: 0.0, sail });
                let i = self.boats.len() - 1;
                self.consume_held(1);
                self.riding_boat = Some(i);
                self.player.pos = bob + Vec3::new(0.0, 0.55, 0.0);
                self.player.vel = Vec3::ZERO;
                self.audio.play(Sfx::Splash, Some(bob));
                self.toast = Some((if sail { "SAILBOAT - FAST - WASD TO SAIL, SHIFT TO DISMOUNT" } else { "BOAT - WASD TO ROW, SHIFT TO DISMOUNT" }.into(), 2.0));
                rclick_used = true;
            }
        }
        if rclick && !rclick_used && !held.map_or(false, |s| matches!(s.id, items::ITEM_BOAT | items::ITEM_SAILBOAT)) {
            let mut best: Option<(f32, usize)> = None;
            for (i, b) in self.boats.iter().enumerate() {
                let to = (b.pos + Vec3::new(0.0, 0.3, 0.0)) - eye;
                let d = to.length();
                if d < 4.5 && to.normalize_or_zero().dot(dir) > 0.55 {
                    if best.map_or(true, |(bd, _)| d < bd) {
                        best = Some((d, i));
                    }
                }
            }
            if let Some((_, i)) = best {
                self.riding_boat = Some(i);
                self.player.pos = self.boats[i].pos + Vec3::new(0.0, 0.55, 0.0);
                self.player.vel = Vec3::ZERO;
                self.audio.play(Sfx::Splash, Some(self.boats[i].pos));
                self.toast = Some(("BOAT - WASD TO ROW, SHIFT TO DISMOUNT".into(), 1.8));
                rclick_used = true;
            }
        }
        // Crystal Idol / Frozen Idol summon their bosses
        if rclick && !rclick_used {
            if let Some(st) = held {
                let boss = match st.id {
                    items::ITEM_CRYSTAL_IDOL => Some((
                        mobs::MobKind::CrystalWarden,
                        "A CRYSTAL WARDEN ALREADY ROAMS",
                        "CRYSTAL WARDEN AWAKENED!",
                        atlas::t::AMETHYST_BLOCK,
                    )),
                    items::ITEM_FROZEN_IDOL => Some((
                        mobs::MobKind::FrostTitan,
                        "A FROST TITAN ALREADY ROAMS",
                        "FROST TITAN AWAKENED!",
                        atlas::t::ICE,
                    )),
                    items::ITEM_SKY_IDOL => Some((
                        mobs::MobKind::SkyWarden,
                        "A SKY WARDEN ALREADY ROAMS",
                        "SKY WARDEN AWAKENED!",
                        atlas::t::SEA_LANTERN,
                    )),
                    items::ITEM_LICH_IDOL => Some((
                        mobs::MobKind::Lich,
                        "AN ANCIENT LICH ALREADY ROAMS",
                        "ANCIENT LICH AWAKENED!",
                        atlas::t::SKELETON_FACE,
                    )),
                    items::ITEM_ARENA_HORN => Some((
                        mobs::MobKind::ArenaChampion,
                        "AN ARENA CHAMPION ALREADY ROAMS",
                        "ARENA CHAMPION AWAKENED!",
                        atlas::t::GOLD_BLOCK,
                    )),
                    _ => None,
                };
                if let Some((kind, already_msg, wake_msg, tile)) = boss {
                    if self.mobs.iter().any(|m| m.kind == kind && m.health > 0.0) {
                        self.toast = Some((already_msg.into(), 1.8));
                        self.audio.play(Sfx::CraftFail, None);
                        rclick_used = true;
                    } else {
                        let f = self.player.forward();
                        let fh = Vec3::new(f.x, 0.0, f.z).normalize_or_zero();
                        let sx = (self.player.pos.x + fh.x * 4.0).floor() as i32;
                        let sz = (self.player.pos.z + fh.z * 4.0).floor() as i32;
                        if self.world.is_loaded(sx, sz) {
                            if let Some(top) = self.world.highest_solid(sx, sz) {
                                let pos = Vec3::new(sx as f32 + 0.5, top as f32 + 1.02, sz as f32 + 0.5);
                                let mut g = mobs::Mob::new(kind, pos);
                                g.yaw = self.player.yaw + std::f32::consts::PI;
                                self.mobs.push(g);
                                if !creative {
                                    self.consume_held(1);
                                }
                                self.spawn_particles_at(pos + Vec3::new(0.0, 1.4, 0.0), tile, 28);
                                self.audio.play(Sfx::MobAmbient(kind), Some(pos));
                                self.toast = Some((wake_msg.into(), 2.5));
                                rclick_used = true;
                            }
                        }
                    }
                }
            }
        }
        // farming: fertilize crops, plant seeds/produce on farmland, till soil with a shovel
        if rclick && !rclick_used {
            if let Some(h) = hit {
                if held.map(|s| s.id) == Some(items::ITEM_FERTILIZER) && is_crop(h.id) {
                    if let Some(next) = crate::block::crop_next(h.id) {
                        if self.world.set_block(h.block.x, h.block.y, h.block.z, next) {
                            self.net_block_changed(h.block.x, h.block.y, h.block.z, next);
                            if crate::block::crop_stage(next) >= 2 {
                                self.world.crop_growth.remove(&(h.block.x, h.block.y, h.block.z));
                            }
                            if !creative {
                                self.consume_held(1);
                            }
                            let c = Vec3::new(h.block.x as f32 + 0.5, h.block.y as f32 + 0.35, h.block.z as f32 + 0.5);
                            self.spawn_particles_at(c, atlas::t::CAVE_MOSS, 10);
                            self.audio.play(Sfx::Craft, Some(c));
                            self.place_cooldown = 0.25;
                            rclick_used = true;
                        }
                    } else {
                        self.toast = Some(("ALREADY RIPE".into(), 1.2));
                        self.audio.play(Sfx::CraftFail, None);
                        rclick_used = true;
                    }
                } else if let Some(st) = held {
                    if let Some(crop) = items::seed_crop_block(st.id) {
                        let target = h.block + h.normal;
                        if h.id == FARMLAND
                            && h.normal == IVec3::new(0, 1, 0)
                            && self.world.get_block(target.x, target.y, target.z) == AIR
                        {
                            if self.world.set_block(target.x, target.y, target.z, crop) {
                                self.world.crop_growth.insert((target.x, target.y, target.z), 0.0);
                                self.world.notify_fluid(target.x, target.y, target.z);
                                self.net_block_changed(target.x, target.y, target.z, crop);
                                if !creative {
                                    self.consume_held(1);
                                }
                                let c = Vec3::new(target.x as f32 + 0.5, target.y as f32 + 0.3, target.z as f32 + 0.5);
                                self.spawn_particles_at(c, def(crop).top, 6);
                                self.audio.play(Sfx::BlockPlace(FARMLAND), Some(c));
                                self.place_cooldown = 0.2;
                                self.ach("farming");
                                rclick_used = true;
                            }
                        }
                    } else if let Some((ToolKind::Shovel, _)) = items::tool_info(st.id) {
                        if matches!(h.id, GRASS | DIRT | PODZOL) {
                            let (ax, ay, az) = (h.block.x, h.block.y + 1, h.block.z);
                            let above_id = self.world.get_block(ax, ay, az);
                            if above_id == AIR || (is_plant(above_id) && above_id != DOOR_OPEN) {
                                if self.world.set_block(h.block.x, h.block.y, h.block.z, FARMLAND) {
                                    if above_id != AIR {
                                        self.world.set_block(ax, ay, az, AIR);
                                        self.net_block_changed(ax, ay, az, AIR);
                                    }
                                    self.net_block_changed(h.block.x, h.block.y, h.block.z, FARMLAND);
                                    self.world.notify_fluid(h.block.x, h.block.y, h.block.z);
                                    if !creative && self.damage_held_tool(1) {
                                        self.audio.play(Sfx::ToolBreak, None);
                                    }
                                    let c = Vec3::new(h.block.x as f32 + 0.5, h.block.y as f32 + 0.55, h.block.z as f32 + 0.5);
                                    self.spawn_particles_at(c, atlas::t::DIRT, 8);
                                    self.audio.play(Sfx::BlockPlace(FARMLAND), Some(c));
                                    self.place_cooldown = 0.25;
                                    rclick_used = true;
                                }
                            }
                        }
                    }
                }
            }
        }
        // drinking a potion applies its effect and consumes the bottle
        if rclick && !rclick_used {
            if let Some(st) = held {
                if let Some((effect, secs)) = items::potion_effect(st.id) {
                    self.player.add_effect(effect, secs);
                    self.consume_held(1);
                    self.audio.play(Sfx::Eat, None);
                    self.ach("drink_potion");
                    self.toast = Some((format!("{} {}s", items::EFFECT_NAMES[effect], secs as i32), 1.5));
                    self.place_cooldown = 0.35;
                    rclick_used = true;
                }
            }
        }
        // right-click with a Backpack opens the portable 9-slot storage
        if rclick && !rclick_used && held.map_or(false, |s| s.id == items::ITEM_BACKPACK) {
            self.open_inventory(InvUi::Backpack);
            self.ach("backpack");
            self.audio.play(Sfx::UiOpen, None);
            rclick_used = true;
        }
        // pet whistle: command every tamed pet to stay or follow
        if rclick && !rclick_used && held.map_or(false, |s| s.id == items::ITEM_PET_WHISTLE) {
            let any_follow = self.mobs.iter().any(|m| m.tamed && m.health > 0.0 && !m.sitting);
            let any_pet = self.mobs.iter().any(|m| m.tamed && m.health > 0.0);
            if !any_pet {
                self.toast = Some(("NO PETS".into(), 1.2));
                self.audio.play(Sfx::CraftFail, None);
            } else {
                for m in self.mobs.iter_mut() {
                    if m.tamed && m.health > 0.0 {
                        m.sitting = any_follow;
                    }
                }
                self.toast = Some((if any_follow { "PETS: STAY" } else { "PETS: FOLLOW" }.into(), 1.4));
                self.audio.play(Sfx::UiClick, None);
            }
            rclick_used = true;
        }
        // buckets: scoop a liquid source, or place the carried liquid into the targeted cell
        if rclick && !rclick_used {
            if let Some(held_item) = held {
                if held_item.id == items::ITEM_BUCKET {
                    if let Some(lh) = self.world.raycast_liquid(eye, dir, PLAYER_REACH) {
                        let fill = match lh.id {
                            WATER => Some(items::ITEM_WATER_BUCKET),
                            LAVA => Some(items::ITEM_LAVA_BUCKET),
                            _ => None,
                        };
                        if let Some(fill_id) = fill {
                            self.world.set_block(lh.block.x, lh.block.y, lh.block.z, AIR);
                            self.world.notify_fluid(lh.block.x, lh.block.y, lh.block.z);
                            let i = self.player.selected.min(8);
                            self.player.inv.slots[i] = Some(ItemStack::new(fill_id, 1));
                            let p = Vec3::new(lh.block.x as f32 + 0.5, lh.block.y as f32 + 0.5, lh.block.z as f32 + 0.5);
                            self.audio.play(if lh.id == WATER { Sfx::Splash } else { Sfx::LavaSizzle }, Some(p));
                            self.place_cooldown = 0.25;
                            rclick_used = true;
                        }
                    }
                } else if held_item.id == items::ITEM_WATER_BUCKET || held_item.id == items::ITEM_LAVA_BUCKET {
                    if let Some(h) = hit {
                        let t = h.block + h.normal;
                        let cur = self.world.get_block(t.x, t.y, t.z);
                        if (cur == AIR || (is_plant(cur) && cur != FIRE && cur != NETHER_PORTAL))
                            && t.y >= 1
                            && t.y < crate::world::WORLD_HEIGHT as i32
                        {
                            let fluid = if held_item.id == items::ITEM_WATER_BUCKET { WATER } else { LAVA };
                            if self.world.set_block(t.x, t.y, t.z, fluid) {
                                self.world.notify_fluid(t.x, t.y, t.z);
                                let i = self.player.selected.min(8);
                                self.player.inv.slots[i] = Some(ItemStack::new(items::ITEM_BUCKET, 1));
                                self.place_cooldown = 0.25;
                                let c = Vec3::new(t.x as f32 + 0.5, t.y as f32 + 0.5, t.z as f32 + 0.5);
                                self.audio.play(if fluid == WATER { Sfx::Splash } else { Sfx::LavaSizzle }, Some(c));
                                rclick_used = true;
                            }
                        }
                    }
                }
            }
        }
        if rclick && npc_is_target && !rclick_used {
            if let Some((idx, _)) = npc_hit {
                self.open_npc_dialogue(idx);
                rclick_used = true;
            }
        }
        if rclick && villager_is_target && !rclick_used {
            let vi = villager_hit.unwrap().0;
            let v = &self.villagers[vi];
            let key = (v.village.0, v.village.1, v.index);
            self.open_inventory(InvUi::Trade(key));
            self.audio.play(Sfx::UiOpen, None);
            rclick_used = true;
        }
        // right-click a wandering caravan trader to open its shop
        if rclick && !rclick_used {
            let hit_caravan = if let Some(c) = self.caravan.as_ref() {
                let (sa, ca) = c.yaw.sin_cos();
                let mut found = false;
                for oz in [-0.25f32, 0.55f32] {
                    let ox = 1.18f32;
                    let wx = c.pos.x + ox * ca + oz * sa;
                    let wz = c.pos.z - ox * sa + oz * ca;
                    let to = Vec3::new(wx, c.pos.y + 1.25, wz) - eye;
                    let d = to.length();
                    if d < 5.0 && to.normalize_or_zero().dot(dir) > 0.55 {
                        found = true;
                    }
                }
                found
            } else {
                false
            };
            if hit_caravan {
                self.shop_title = "WANDERING CARAVAN".to_string();
                self.open_inventory(InvUi::Caravan);
                self.audio.play(Sfx::UiOpen, None);
                rclick_used = true;
            }
        }
        // right-click mobs: ride horses, tame pets (wolf + bone, cat + raw fish), sit/follow
        if rclick && !rclick_used && mob_is_target {
            if let Some((idx, t)) = mob_hit {
                let kind = self.mobs[idx].kind;
                let held_id = held.map(|s| s.id);
                if kind == mobs::MobKind::Horse && !self.mobs[idx].ridden && self.riding_cart.is_none() && self.riding_boat.is_none() {
                    self.riding_horse = Some(idx);
                    self.mobs[idx].ridden = true;
                    self.player.pos = self.mobs[idx].pos + Vec3::new(0.0, 1.35, 0.0);
                    self.player.vel = Vec3::ZERO;
                    self.audio.play(Sfx::MobAmbient(kind), Some(self.mobs[idx].pos));
                    self.toast = Some(("RIDING HORSE - WASD / SPACE JUMP / SHIFT DISMOUNT".into(), 2.0));
                    rclick_used = true;
                } else if kind == mobs::MobKind::Wolf && !self.mobs[idx].tamed && held_id == Some(items::ITEM_BONE) {
                    if self.tamed_pet_count() >= 4 {
                        self.toast = Some(("PET LIMIT (4)".into(), 1.6));
                        self.audio.play(Sfx::CraftFail, None);
                        rclick_used = true;
                    } else {
                    self.mobs[idx].tamed = true;
                    self.mobs[idx].hurt_timer = 0.0;
                    self.mobs[idx].flee_timer = 0.0;
                    self.consume_held(1);
                    let point = eye + dir * t;
                    self.spawn_particles_at(point, atlas::t::WOLF_FACE, 10);
                    self.audio.play(Sfx::MobAmbient(mobs::MobKind::Wolf), Some(point));
                    self.toast = Some(("WOLF TAMED".into(), 1.4));
                    self.ach("pet");
                    if self.tamed_pet_count() >= 4 { self.ach("zookeeper"); }
                    self.place_cooldown = 0.25;
                    rclick_used = true;
                    }
                } else if kind == mobs::MobKind::Cat && !self.mobs[idx].tamed && held_id == Some(items::ITEM_RAW_FISH) {
                    if self.tamed_pet_count() >= 4 {
                        self.toast = Some(("PET LIMIT (4)".into(), 1.6));
                        self.audio.play(Sfx::CraftFail, None);
                        rclick_used = true;
                    } else {
                    self.mobs[idx].tamed = true;
                    self.mobs[idx].hurt_timer = 0.0;
                    self.mobs[idx].flee_timer = 0.0;
                    self.consume_held(1);
                    let point = eye + dir * t;
                    self.spawn_particles_at(point, atlas::t::WOOL_WHITE + 2, 10);
                    self.audio.play(Sfx::MobAmbient(mobs::MobKind::Cat), Some(point));
                    self.toast = Some(("CAT TAMED".into(), 1.4));
                    self.ach("pet");
                    if self.tamed_pet_count() >= 4 { self.ach("zookeeper"); }
                    self.place_cooldown = 0.25;
                    rclick_used = true;
                    }
                } else if kind == mobs::MobKind::Parrot && !self.mobs[idx].tamed
                    && matches!(held_id, Some(items::ITEM_SEEDS) | Some(items::ITEM_STRAWBERRY) | Some(items::ITEM_CABBAGE))
                {
                    if self.tamed_pet_count() >= 4 {
                        self.toast = Some(("PET LIMIT (4)".into(), 1.6));
                        self.audio.play(Sfx::CraftFail, None);
                        rclick_used = true;
                    } else {
                    self.mobs[idx].tamed = true;
                    self.mobs[idx].hurt_timer = 0.0;
                    self.mobs[idx].flee_timer = 0.0;
                    self.consume_held(1);
                    let point = eye + dir * t;
                    self.spawn_particles_at(point, atlas::t::WOOL_WHITE + 1, 10);
                    self.audio.play(Sfx::MobAmbient(mobs::MobKind::Parrot), Some(point));
                    self.toast = Some(("PARROT TAMED".into(), 1.4));
                    self.ach("pet");
                    if self.tamed_pet_count() >= 4 { self.ach("zookeeper"); }
                    self.place_cooldown = 0.25;
                    rclick_used = true;
                    }
                } else if self.mobs[idx].tamed
                    && matches!(kind, mobs::MobKind::Wolf | mobs::MobKind::Cat | mobs::MobKind::Parrot)
                    && held_id != Some(items::ITEM_BONE)
                {
                    let sit = !self.mobs[idx].sitting;
                    self.mobs[idx].sitting = sit;
                    let point = eye + dir * t;
                    self.audio.play(Sfx::MobAmbient(kind), Some(point));
                    self.toast = Some((if sit { "PET SITTING" } else { "PET FOLLOWING" }.into(), 1.4));
                    rclick_used = true;
                }
            }
        }
        if rclick && !rclick_used {
            if let Some(h) = hit {
                if h.id == LEVER {
                    self.world.toggle_lever(h.block.x, h.block.y, h.block.z);
                    self.world.resolve_redstone();
                    self.audio.play(Sfx::UiClick, Some(Vec3::new(h.block.x as f32 + 0.5, h.block.y as f32 + 0.5, h.block.z as f32 + 0.5)));
                    rclick_used = true;
                } else if h.id == REPEATER_OFF || h.id == REPEATER_ON {
                    if self.world.cycle_repeater(h.block.x, h.block.y, h.block.z) {
                        self.world.resolve_redstone();
                        self.audio.play(Sfx::UiClick, Some(Vec3::new(h.block.x as f32 + 0.5, h.block.y as f32 + 0.5, h.block.z as f32 + 0.5)));
                    }
                    rclick_used = true;
                } else if held.map(|s| s.id) == Some(items::ITEM_IGNITER) {
                    let c = Vec3::new(h.block.x as f32 + 0.5, h.block.y as f32 + 0.5, h.block.z as f32 + 0.5);
                    if h.id == TNT {
                        if self.world.arm_tnt((h.block.x, h.block.y, h.block.z), 2.5) {
                            self.ach("tnt");
                            self.audio.play(Sfx::FireCrackle, Some(c));
                        }
                    } else if h.id == OBSIDIAN && self.world.try_ignite_portal(h.block.x, h.block.y, h.block.z) {
                        self.audio.play(Sfx::Craft, Some(c));
                    } else {
                        let t = h.block + h.normal;
                        if self.world.ignite_at(t.x, t.y, t.z, (h.block.x, h.block.y, h.block.z)) {
                            let fp = Vec3::new(t.x as f32 + 0.5, t.y as f32 + 0.5, t.z as f32 + 0.5);
                            self.audio.play(Sfx::FireCrackle, Some(fp));
                        } else {
                            self.audio.play(Sfx::CraftFail, None);
                            self.toast = Some(("CAN'T IGNITE THERE".into(), 1.3));
                        }
                    }
                    rclick_used = true;
                } else if h.id == END_PORTAL_FRAME && held.map_or(false, |s| s.id == items::ITEM_AETHER_CRYSTAL) {
                    let c = Vec3::new(h.block.x as f32 + 0.5, h.block.y as f32 + 0.5, h.block.z as f32 + 0.5);
                    if self.world.try_ignite_aether_portal(h.block.x, h.block.y, h.block.z) {
                        self.consume_held(1);
                        self.audio.play(Sfx::Craft, Some(c));
                        self.spawn_particles_at(c + Vec3::new(0.0, 0.4, 0.0), atlas::t::SEA_LANTERN, 14);
                        self.toast = Some(("AETHER PORTAL OPEN".into(), 2.0));
                    } else {
                        self.audio.play(Sfx::CraftFail, Some(c));
                        self.toast = Some(("NEED A 3x3 RING OF 8 FRAMES".into(), 1.8));
                    }
                    rclick_used = true;
                } else if h.id == END_PORTAL_FRAME && held.map_or(false, |s| s.id == items::ITEM_ENDER_EYE) {
                    let c = Vec3::new(h.block.x as f32 + 0.5, h.block.y as f32 + 0.5, h.block.z as f32 + 0.5);
                    if self.world.try_ignite_end_portal(h.block.x, h.block.y, h.block.z) {
                        self.consume_held(1);
                        self.audio.play(Sfx::Craft, Some(c));
                        self.spawn_particles_at(c + Vec3::new(0.0, 0.4, 0.0), atlas::t::END_PORTAL, 12);
                        self.toast = Some(("END PORTAL OPEN".into(), 2.0));
                    } else {
                        self.audio.play(Sfx::CraftFail, Some(c));
                        self.toast = Some(("NEED A 3x3 RING OF 8 FRAMES".into(), 1.8));
                    }
                    rclick_used = true;
                } else if h.id == QUEST_BOARD {
                    self.open_quest_pos = (h.block.x, h.block.y, h.block.z);
                    self.open_inventory(InvUi::Quests);
                    self.audio.play(Sfx::OpenStation(h.id), Some(Vec3::new(h.block.x as f32 + 0.5, h.block.y as f32 + 0.5, h.block.z as f32 + 0.5)));
                    rclick_used = true;
                } else if h.id == TRIAL_ALTAR {
                    let center = Vec3::new(h.block.x as f32 + 0.5, h.block.y as f32 + 1.0, h.block.z as f32 + 0.5);
                    self.start_trial(center);
                    rclick_used = true;
                } else if h.id == ANVIL {
                    self.open_inventory(InvUi::Anvil);
                    self.audio.play(Sfx::OpenStation(h.id), Some(Vec3::new(h.block.x as f32 + 0.5, h.block.y as f32 + 0.5, h.block.z as f32 + 0.5)));
                    rclick_used = true;
                } else if h.id == CRAFTING_TABLE {
                    self.open_inventory(InvUi::Survival { table: true });
                    self.audio.play(Sfx::OpenStation(h.id), Some(Vec3::new(h.block.x as f32 + 0.5, h.block.y as f32 + 0.5, h.block.z as f32 + 0.5)));
                    rclick_used = true;
                } else if h.id == FURNACE {
                    self.open_inventory(InvUi::Furnace((h.block.x, h.block.y, h.block.z)));
                    self.audio.play(Sfx::OpenStation(h.id), Some(Vec3::new(h.block.x as f32 + 0.5, h.block.y as f32 + 0.5, h.block.z as f32 + 0.5)));
                    rclick_used = true;
                } else if h.id == CHEST || h.id == BARREL {
                    self.open_inventory(InvUi::Chest((h.block.x, h.block.y, h.block.z)));
                    self.audio.play(Sfx::OpenStation(h.id), Some(Vec3::new(h.block.x as f32 + 0.5, h.block.y as f32 + 0.5, h.block.z as f32 + 0.5)));
                    rclick_used = true;
                } else if h.id == BREWING_STAND {
                    let c = Vec3::new(h.block.x as f32 + 0.5, h.block.y as f32 + 0.5, h.block.z as f32 + 0.5);
                    if let Some(pid) = items::brew_potion(&mut self.player.inv) {
                        let st = ItemStack::new(pid, 1);
                        if let Some(left) = self.player.inv.add(st) {
                            self.scatter_item(c + Vec3::new(0.0, 0.4, 0.0), left);
                        }
                        self.toast = Some((format!("BREWED {}", items::item_props(pid).name), 1.5));
                        self.ach("potion");
                        self.audio.play(Sfx::Craft, Some(c));
                        self.spawn_particles_at(c + Vec3::new(0.0, 0.6, 0.0), atlas::t::GLOW_MUSHROOM, 8);
                        self.place_cooldown = 0.4;
                    } else {
                        self.toast = Some(("NEED EMPTY BOTTLE + HERBS/REDSTONE/GOLD".into(), 1.8));
                        self.audio.play(Sfx::CraftFail, Some(c));
                    }
                    rclick_used = true;
                }
            }
            if !rclick_used && !creative && self.place_cooldown <= 0.0 {
                if let Some(h_item) = held {
                    if let Some((gain, rotten)) = items::item_props(h_item.id).food {
                        if self.player.hunger < 20.0 {
                            self.player.hunger = (self.player.hunger + gain).min(20.0);
                            self.consume_held(1);
                            self.ach("food");
                            if h_item.id == items::ITEM_GOLDEN_BREAD {
                                self.player.add_effect(items::EFFECT_REGEN, 8.0);
                            }
                            if h_item.id == items::ITEM_GOLDEN_FISH_STEW {
                                self.player.add_effect(items::EFFECT_REGEN, 5.0);
                            }
                            if h_item.id == items::ITEM_GARDEN_SALAD {
                                self.player.add_effect(items::EFFECT_REGEN, 3.0);
                            }
                            if h_item.id == items::ITEM_ROASTED_VEGGIES {
                                self.player.add_effect(items::EFFECT_REGEN, 2.0);
                            }
                            if h_item.id == items::ITEM_SPICED_TOMATO_STEW {
                                self.player.add_effect(items::EFFECT_REGEN, 5.0);
                            }
                            if h_item.id == items::ITEM_BERRY_PIE {
                                self.player.add_effect(items::EFFECT_REGEN, 3.0);
                            }
                            if h_item.id == items::ITEM_COLESLAW {
                                self.player.add_effect(items::EFFECT_REGEN, 2.0);
                            }
                            if h_item.id == items::ITEM_STUFFED_CABBAGE {
                                self.player.add_effect(items::EFFECT_REGEN, 4.0);
                            }
                            if h_item.id == items::ITEM_STRAWBERRY_SMOOTHIE {
                                self.player.add_effect(items::EFFECT_SPEED, 12.0);
                            }
                            self.audio.play(Sfx::Eat, None);
                            let name = items::item_props(h_item.id).name;
                            if rotten && self.mob_rng.f32() < 0.3 {
                                self.player.damage(1.5);
                                self.toast = Some(("ROTTEN FLESH MADE YOU SICK".into(), 1.6));
                            } else {
                                self.toast = Some((format!("ATE {}", name), 1.2));
                            }
                            self.place_cooldown = 0.5;
                        } else {
                            self.toast = Some(("NOT HUNGRY".into(), 1.0));
                            self.audio.play(Sfx::CraftFail, None);
                        }
                        rclick_used = true;
                    }
                }
            }
        }

        // ---- attack a villager under the crosshair ----
        if self.mouse_left && villager_is_target && self.attack_cooldown <= 0.0 {
            if let Some((idx, t)) = villager_hit {
                self.attack_cooldown = items::attack_cooldown(held);
                self.hand_swing = 1.0;
                let point = eye + dir * t;
                let dirh = Vec3::new(dir.x, 0.0, dir.z).normalize_or_zero();
                let dmg = items::attack_damage(held) + self.player.strength_bonus() + self.player.rune_damage_bonus() + self.mob_rng.f32() * 0.5;
                let village;
                {
                    let v = &mut self.villagers[idx];
                    village = v.village;
                    v.hurt(dmg, self.player.pos);
                    v.vel.x += dirh.x * 4.0;
                    v.vel.z += dirh.z * 4.0;
                    v.vel.y = 3.5;
                }
                self.world.add_reputation(village, villagers::REP_HIT_LOSS);
                self.spawn_particles_at(point, atlas::t::WOOL_WHITE + 1, 8);
                self.audio.play(Sfx::VillagerHurt, Some(point));
                self.weapon_on_hit(held);
                if held.map_or(false, |s| items::is_durable_held(s.id)) && !creative {
                    if self.damage_held_tool(1) {
                        self.audio.play(Sfx::ToolBreak, None);
                    }
                }
            }
        }

        // ---- attack the mob under the crosshair ----
        if self.mouse_left && mob_is_target && self.attack_cooldown <= 0.0 {
            if let Some((idx, t)) = mob_hit {
                self.attack_cooldown = items::attack_cooldown(held);
                self.hand_swing = 1.0;
                let point = eye + dir * t;
                let dirh = Vec3::new(dir.x, 0.0, dir.z).normalize_or_zero();
                let dmg = items::attack_damage(held) + self.player.strength_bonus() + self.player.rune_damage_bonus() + self.mob_rng.f32() * 0.5;
                let rune_fire = self.player.inv.has_rune(items::ITEM_RUNE_FIRE);
                let rune_frost = self.player.inv.has_rune(items::ITEM_RUNE_FROST);
                let rune_storm = self.player.inv.has_rune(items::ITEM_RUNE_STORM) && self.mob_rng.f32() < 0.25;
                if self.net_is_client() {
                    if let Some(NetSession::Client { client, .. }) = self.net.as_mut() {
                        client.send(&crate::net::ClientMsg::HitMob { idx: idx as u32, dmg });
                    }
                }
                let tile;
                let mob_kind;
                {
                    let mob = &mut self.mobs[idx];
                    mob.health -= dmg;
                    mob.hurt_timer = 0.35;
                    mob.flee_timer = 6.0;
                    let champ = held.map_or(false, |s| s.id == items::ITEM_CHAMPION_BLADE);
                    let kb = if champ { 7.5 } else { 5.0 };
                    mob.vel.x += dirh.x * kb;
                    mob.vel.z += dirh.z * kb;
                    mob.vel.y = if champ { 5.5 } else { 4.5 };
                    let fire_lvl = held.map_or(0, |s| items::ench_level(&s, items::ENCH_FIRE_ASPECT));
                    if fire_lvl > 0 && mob.health > 0.0 {
                        mob.burning = mob.burning.max(2.0 + fire_lvl as f32);
                    }
                    if mob.health > 0.0 {
                        if rune_fire {
                            mob.burning = mob.burning.max(3.0);
                        }
                        if rune_frost {
                            mob.vel.x *= 0.35;
                            mob.vel.z *= 0.35;
                            mob.attack_cooldown = mob.attack_cooldown.max(1.2);
                        }
                        if rune_storm {
                            mob.health -= 4.0;
                        }
                    }
                    tile = mob.kind.body_color_tile();
                    mob_kind = mob.kind;
                    if mob_kind == mobs::MobKind::Enderman && mob.health > 0.0 {
                        // teleport away in a burst of purple particles
                        let ang = self.mob_rng.f32() * std::f32::consts::TAU;
                        let dist = 7.0 + self.mob_rng.f32() * 8.0;
                        let nx = (mob.pos.x + ang.cos() * dist).floor() as i32;
                        let nz = (mob.pos.z + ang.sin() * dist).floor() as i32;
                        if self.world.is_loaded(nx, nz) {
                            if let Some(top) = self.world.highest_solid(nx, nz) {
                                mob.pos = Vec3::new(nx as f32 + 0.5, top as f32 + 1.02, nz as f32 + 0.5);
                                mob.vel = Vec3::ZERO;
                            }
                        }
                    }
                }
                if held.map_or(false, |s| s.id == items::ITEM_DRAGONBONE_GREATSWORD) {
                    // greatsword cleave: splash half damage to nearby enemies
                    let tp = self.mobs[idx].pos;
                    for (j, other) in self.mobs.iter_mut().enumerate() {
                        if j == idx || other.health <= 0.0 || other.tamed {
                            continue;
                        }
                        if other.pos.distance(tp) < 2.6 {
                            other.health -= dmg * 0.5;
                            other.hurt_timer = 0.3;
                        }
                    }
                }
                self.spawn_particles_at(point, tile, 9);
                if rune_fire {
                    self.spawn_particles_at(point, atlas::t::LAVA, 4);
                }
                if rune_frost {
                    self.spawn_particles_at(point, atlas::t::ICE, 4);
                }
                if rune_storm {
                    self.spawn_particles_at(point, atlas::t::AMETHYST_BLOCK, 8);
                    self.audio.play(Sfx::Thunder, Some(point));
                }
                self.audio.play(Sfx::MobHurt(mob_kind), Some(point));
                self.weapon_on_hit(held);
                if held.map_or(false, |s| items::is_durable_held(s.id)) && !creative {
                    if self.damage_held_tool(1) {
                        self.audio.play(Sfx::ToolBreak, None);
                    }
                }
            }
        }

        // ---- PvP: attack a remote LAN player under the crosshair ----
        if self.mouse_left && player_is_target && self.attack_cooldown <= 0.0 {
            if let Some((idx, t)) = player_hit {
                self.attack_cooldown = items::attack_cooldown(held);
                self.hand_swing = 1.0;
                let point = eye + dir * t;
                let dmg = items::attack_damage(held) + self.player.strength_bonus() + self.player.rune_damage_bonus() + self.mob_rng.f32() * 0.5;
                let target = self.remote_players[idx].id;
                let from = crate::net::local_name();
                if self.net_is_host() {
                    if let Some(NetSession::Host { host }) = self.net.as_mut() {
                        host.send(target, &crate::net::ServerMsg::Damage { from, dmg });
                    }
                } else if let Some(NetSession::Client { client, .. }) = self.net.as_mut() {
                    client.send(&crate::net::ClientMsg::HitPlayer { target, dmg });
                }
                self.spawn_particles_at(point, atlas::t::WOOL_WHITE + 1, 8);
                self.audio.play(Sfx::PlayerHurt, Some(point));
                self.weapon_on_hit(held);
                if held.map_or(false, |s| items::is_durable_held(s.id)) && !creative {
                    if self.damage_held_tool(1) {
                        self.audio.play(Sfx::ToolBreak, None);
                    }
                }
            }
        }

        // ---- breaking ----
        if self.mouse_left && !mob_is_target && !villager_is_target && !player_is_target && !npc_is_target {
            if let Some(h) = hit {
                let hardness = def(h.id).hardness;
                if hardness < 0.0 {
                    self.breaking = Some(h.block);
                    self.break_progress = 0.0;
                } else {
                    let bt = if creative {
                        Some((hardness * 0.08).max(0.05))
                    } else {
                        items::break_time(h.id, held).map(|t| {
                            let ring = if self.player.inv.has_accessory(items::ITEM_RING_FORTUNE) { 0.75 } else { 1.0 };
                            t * ring / self.player.mining_mult()
                        })
                    };
                    match bt {
                        None => {
                            let (_, min_tier) = items::block_mining(h.id);
                            if let Some(t) = min_tier {
                                self.break_need_hint = Some(items::required_pickaxe(t));
                            }
                            self.breaking = Some(h.block);
                            self.break_progress = 0.0;
                        }
                        Some(time) => {
                            if self.breaking == Some(h.block) {
                                self.break_progress += dt / time.max(0.05);
                            } else {
                                self.breaking = Some(h.block);
                                self.break_progress = 0.0;
                            }
                            if self.mining_sfx_timer <= 0.0 {
                                self.mining_sfx_timer = 0.22;
                                self.hand_swing = self.hand_swing.max(0.75);
                                let c = Vec3::new(h.block.x as f32 + 0.5, h.block.y as f32 + 0.5, h.block.z as f32 + 0.5);
                                self.audio.play(Sfx::MiningHit(h.id), Some(c));
                            }
                            if self.break_progress >= 1.0 {
                                self.break_block(h.block, h.id, held);
                                self.breaking = None;
                                self.break_progress = 0.0;
                            }
                        }
                    }
                }
            } else {
                self.breaking = None;
                self.break_progress = 0.0;
            }
        } else {
            self.breaking = None;
            self.break_progress = 0.0;
        }

        // ---- placing blocks ----
        if self.mouse_right && self.place_cooldown <= 0.0 && !rclick_used {
            if let Some(h) = hit {
                let target = h.block + h.normal;
                let existing = self.world.get_block(target.x, target.y, target.z);
                let sel_block = held.and_then(|s| items::block_of_item(s.id));
                if let Some(sel) = sel_block {
                    if existing == AIR || is_plant(existing) || is_liquid(existing) {
                        let mut allowed = target.y >= 1 && target.y < crate::world::WORLD_HEIGHT as i32;
                        if is_plant(sel) {
                            if sel == STALACTITE {
                                // ceiling spikes hang from a solid block above
                                let above = self.world.get_block(target.x, target.y + 1, target.z);
                                if !is_solid(above) || is_plant(above) {
                                    allowed = false;
                                }
                            } else if sel == ROPE_LADDER {
                                // ladders may stand on ground or hang against any solid wall
                                let below = self.world.get_block(target.x, target.y - 1, target.z);
                                let wall = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| {
                                    is_solid(self.world.get_block(target.x + dx, target.y, target.z + dz))
                                });
                                if (!is_solid(below) || is_liquid(below) || is_plant(below)) && !wall {
                                    allowed = false;
                                }
                            } else {
                                let below = self.world.get_block(target.x, target.y - 1, target.z);
                                if !is_solid(below) || is_liquid(below) || is_plant(below) {
                                    allowed = false;
                                }
                            }
                        }
                        if allowed && is_solid(sel) && self.block_intersects_player(target) {
                            allowed = false;
                        }
                        if allowed && !placement_supported(sel, h.id, h.normal) {
                            allowed = false;
                            self.toast = Some(("PLACE IT ON TOP OF A SOLID BLOCK".into(), 1.4));
                        }
                        if allowed && self.world.set_block(target.x, target.y, target.z, sel) {
                            self.world.notify_fluid(target.x, target.y, target.z);
                            if matches!(sel, PISTON | STICKY_PISTON | REPEATER_OFF | OBSERVER | CONVEYOR
                                | REDSTONE_NOT | REDSTONE_AND | REDSTONE_OR | TOGGLE_OFF) {
                                let look = self.player.forward();
                                let (ax, ay, az) = (look.x.abs(), look.y.abs(), look.z.abs());
                                let dir_idx = if sel == REPEATER_OFF || matches!(sel, REDSTONE_NOT | REDSTONE_AND | REDSTONE_OR | TOGGLE_OFF) {
                                    if ax >= az {
                                        if look.x >= 0.0 { 0u8 } else { 1 }
                                    } else if look.z >= 0.0 {
                                        4
                                    } else {
                                        5
                                    }
                                } else if ax >= ay && ax >= az {
                                    if look.x >= 0.0 { 0 } else { 1 }
                                } else if ay >= ax && ay >= az {
                                    if look.y >= 0.0 { 2 } else { 3 }
                                } else if look.z >= 0.0 {
                                    4
                                } else {
                                    5
                                };
                                self.world.set_component_facing(target.x, target.y, target.z, dir_idx);
                            }
                            if sel == CHEST || sel == BARREL {
                                // player-placed chests/barrels start empty (no generated chest loot)
                                self.world.chests.insert((target.x, target.y, target.z), items::ChestState::default());
                            }
                            if is_crop(sel) && crate::block::crop_stage(sel) < 2 {
                                self.world.crop_growth.insert((target.x, target.y, target.z), 0.0);
                            }
                            if sel == CRAFTING_TABLE { self.ach("bench"); }
                            if sel == FURNACE { self.ach("furnace"); }
                            let pc = Vec3::new(target.x as f32 + 0.5, target.y as f32 + 0.5, target.z as f32 + 0.5);
                            self.audio.play(Sfx::BlockPlace(sel), Some(pc));
                            self.net_block_changed(target.x, target.y, target.z, sel);
                            if !creative {
                                self.consume_held(1);
                            }
                            self.place_cooldown = 0.18;
                            self.hand_swing = 0.85;
                        }
                    }
                }
            }
        }
    }

    fn break_block(&mut self, pos: IVec3, id: u8, held: Option<ItemStack>) {
        let creative = self.player.mode == GameMode::Creative;
        if matches!(id, OAK_LOG | BIRCH_LOG | CHERRY_LOG | JUNGLE_LOG | AUTUMN_LOG) { self.ach("wood"); }
        if id == STONE { self.ach("stone_age"); }
        if id == DIAMOND_ORE { self.ach("diamonds"); }
        if id == AMETHYST_BLOCK { self.ach("amethyst"); }
        if matches!(id, TALL_GRASS | DRY_GRASS) && !creative && self.mob_rng.f32() < 0.35 {
            self.scatter_item(Vec3::new(pos.x as f32 + 0.5, pos.y as f32 + 0.4, pos.z as f32 + 0.5), ItemStack::new(items::ITEM_WHEAT, 1));
        }
        if matches!(id, TALL_GRASS | DRY_GRASS | FERN) && !creative && self.mob_rng.f32() < 0.45 {
            self.scatter_item(Vec3::new(pos.x as f32 + 0.5, pos.y as f32 + 0.4, pos.z as f32 + 0.5), ItemStack::new(items::ITEM_SEEDS, 1));
        }
        if is_crop(id) {
            self.world.crop_growth.remove(&(pos.x, pos.y, pos.z));
            if !creative {
                let c = Vec3::new(pos.x as f32 + 0.5, pos.y as f32 + 0.4, pos.z as f32 + 0.5);
                let ripe = crate::block::crop_stage(id) >= 2;
                if ripe {
                    self.add_xp(1.5);
                }
                let drops = items::crop_harvest(id, &mut self.mob_rng);
                let crop_chance = (if self.player.inv.has_accessory(items::ITEM_RING_FORTUNE) { 0.25 } else { 0.0 })
                    + self.player.fortune_bonus();
                let bonus = ripe && crop_chance > 0.0
                    && drops.first().is_some() && self.mob_rng.f32() < crop_chance;
                let extra = if bonus { drops.first().copied() } else { None };
                for drop in drops {
                    self.scatter_item(c, drop);
                }
                if let Some(st) = extra {
                    self.scatter_item(c, st);
                }
            }
        }
        self.audio.play(Sfx::BlockBreak(id), Some(Vec3::new(pos.x as f32 + 0.5, pos.y as f32 + 0.5, pos.z as f32 + 0.5)));
        let above = self.world.get_block(pos.x, pos.y + 1, pos.z);
        if id == FURNACE {
            if let Some(f) = self.world.furnaces.remove(&(pos.x, pos.y, pos.z)) {
                let c = Vec3::new(pos.x as f32 + 0.5, pos.y as f32 + 0.6, pos.z as f32 + 0.5);
                for st in [f.input, f.fuel, f.output].into_iter().flatten() {
                    self.scatter_item(c, st);
                }
            }
        }
        if id == CHEST || id == BARREL {
            if self.net_is_client() {
                // the host owns container contents and drops them as shared items
                self.world.chests.remove(&(pos.x, pos.y, pos.z));
            } else {
                // drop the stored contents; an unopened village chest still yields its rolled loot
                let state = self.world.chests.remove(&(pos.x, pos.y, pos.z))
                    .unwrap_or_else(|| self.generated_chest_loot_at((pos.x, pos.y, pos.z)));
                let c = Vec3::new(pos.x as f32 + 0.5, pos.y as f32 + 0.6, pos.z as f32 + 0.5);
                for st in state.slots.into_iter().flatten() {
                    self.scatter_item(c, st);
                }
            }
        }
        if id == PISTON || id == STICKY_PISTON || id == PISTON_HEAD {
            self.world.detach_piston_at(pos.x, pos.y, pos.z);
        }
        if id == CONVEYOR {
            self.world.conveyors.remove(&(pos.x, pos.y, pos.z));
        }
        self.world.set_block(pos.x, pos.y, pos.z, AIR);
        self.world.notify_fluid(pos.x, pos.y, pos.z);
        self.net_block_changed(pos.x, pos.y, pos.z, AIR);
        if id == OBSIDIAN {
            self.world.clear_portal_near(pos.x, pos.y, pos.z);
        }
        self.spawn_break_particles(pos, id);
        if is_plant(above) && above != DOOR_OPEN {
            if is_crop(above) {
                self.world.crop_growth.remove(&(pos.x, pos.y + 1, pos.z));
            }
            self.world.set_block(pos.x, pos.y + 1, pos.z, AIR);
            self.world.notify_fluid(pos.x, pos.y + 1, pos.z);
            self.net_block_changed(pos.x, pos.y + 1, pos.z, AIR);
        }
        if self.world.get_block(pos.x, pos.y - 1, pos.z) == STALACTITE {
            // a hanging spike loses its ceiling anchor together with the block above it
            self.world.set_block(pos.x, pos.y - 1, pos.z, AIR);
        }
        if !creative {
            if let Some(drop) = items::block_drop(id) {
                let c = Vec3::new(pos.x as f32 + 0.5, pos.y as f32 + 0.4, pos.z as f32 + 0.5);
                self.scatter_item(c, drop);
                let ore = matches!(
                    id,
                    COAL_ORE | IRON_ORE | GOLD_ORE | DIAMOND_ORE | REDSTONE_ORE | COPPER_ORE | NETHER_QUARTZ_ORE | AETHER_ORE
                );
                let ore_chance = (if self.player.inv.has_accessory(items::ITEM_RING_FORTUNE) { 0.25 } else { 0.0 })
                    + self.player.fortune_bonus();
                if ore && ore_chance > 0.0 && self.mob_rng.f32() < ore_chance {
                    self.scatter_item(c, drop);
                }
            }
            self.add_xp(items::block_xp(id));
            if let Some(h) = held {
                if h.id == items::ITEM_DIAMOND_DRILL {
                    if self.damage_held_tool(1) {
                        self.audio.play(Sfx::ToolBreak, None);
                    }
                } else if let Some((kind, _)) = items::tool_info(h.id) {
                    let (want, _) = items::block_mining(id);
                    if kind != ToolKind::Sword && want == Some(kind) {
                        if self.damage_held_tool(1) {
                            self.audio.play(Sfx::ToolBreak, None);
                        }
                    }
                }
            }
        }
    }

    fn block_intersects_player(&self, b: IVec3) -> bool {
        let p = &self.player;
        let hw = PLAYER_HALF_WIDTH;
        let (px0, px1) = (p.pos.x - hw, p.pos.x + hw);
        let (py0, py1) = (p.pos.y, p.pos.y + PLAYER_HEIGHT);
        let (pz0, pz1) = (p.pos.z - hw, p.pos.z + hw);
        let (bx0, bx1) = (b.x as f32, b.x as f32 + 1.0);
        let (by0, by1) = (b.y as f32, b.y as f32 + 1.0);
        let (bz0, bz1) = (b.z as f32, b.z as f32 + 1.0);
        px1 > bx0 && px0 < bx1 && py1 > by0 && py0 < by1 && pz1 > bz0 && pz0 < bz1
    }

    fn spawn_break_particles(&mut self, block: IVec3, id: u8) {
        let tile = def(id).top;
        let center = Vec3::new(block.x as f32 + 0.5, block.y as f32 + 0.5, block.z as f32 + 0.5);
        self.spawn_particles_at(center, tile, 12);
    }

    fn spawn_particles_at(&mut self, center: Vec3, tile: u8, count: usize) {
        let pct = self.audio.settings().graphics_particles() as usize;
        let count = if pct == 0 { 0 } else { (count * pct / 100).max(1) };
        let cap = (400 * pct / 100).max(20);
        let base = self.tile_colors[(tile as usize).min(self.tile_colors.len() - 1)];
        let mut seed = (center.x.to_bits()).wrapping_mul(73856093) ^ (center.y.to_bits()).wrapping_mul(19349663) ^ (center.z.to_bits()).wrapping_mul(83492791) ^ (self.tick * 1000.0) as u32;
        for _ in 0..count {
            seed = crate::noise::hash_u32(seed.wrapping_add(0x9e3779b9));
            let r1 = (seed & 0xffff) as f32 / 65536.0;
            let r2 = ((seed >> 8) & 0xffff) as f32 / 65536.0;
            let r3 = ((seed >> 16) & 0xffff) as f32 / 65536.0;
            let life = 0.45 + r3 * 0.45;
            let jitter = 0.82 + r3 * 0.36;
            self.particles.push(Particle {
                pos: Vec3::new(center.x - 0.3 + r1 * 0.6, center.y - 0.3 + r2 * 0.6, center.z - 0.3 + r3 * 0.6),
                vel: Vec3::new((r1 - 0.5) * 3.5, 1.5 + r2 * 3.0, (r2 - 0.5) * 3.5),
                life,
                max_life: life,
                color: [base[0] * jitter, base[1] * jitter, base[2] * jitter, 1.0],
                gravity: 16.0,
            });
        }
        if self.particles.len() > cap {
            let excess = self.particles.len() - cap;
            self.particles.drain(0..excess);
        }
    }

    /// Atmospheric biome / dimension motes: cherry petals, autumn leaves, snow sparkles,
    /// fireflies, spores, crystal motes, bubbles, nether embers and end motes.
    fn spawn_ambient_particles(&mut self, dt: f32) {
        let pct = self.audio.settings().graphics_particles() as usize;
        if pct == 0 || self.loading.is_some() || self.in_menu {
            self.ambient_timer = 0.0;
            return;
        }
        self.ambient_timer -= dt;
        if self.ambient_timer > 0.0 {
            self.ambient_timer = self.ambient_timer.max(0.0);
            return;
        }
        self.ambient_timer = 0.075 / (0.5 + pct as f32 / 100.0);
        let p = self.player.pos;
        let (col, gravity, drift, life_base) = if self.player.head_in_water {
            ([0.72, 0.88, 1.0], -1.2f32, 0.25f32, 1.4f32)
        } else if self.world.dimension == Dimension::Nether {
            ([1.0, 0.52, 0.16], -0.3, 0.35, 1.3)
        } else if self.world.dimension == Dimension::End {
            ([0.78, 0.56, 1.0], 0.05, 0.35, 1.8)
        } else if self.world.dimension == Dimension::Aether {
            ([1.0, 0.93, 0.55], -0.15, 0.4, 2.0)
        } else {
            use crate::world::Biome::*;
            let colinfo = self.world.column_info(p.x.floor() as i32, p.z.floor() as i32);
            let daylight = self.world.daylight();
            match colinfo.biome {
                CherryGrove => ([1.0, 0.72, 0.82], 1.6, 0.8, 3.2),
                AutumnForest => ([0.86, 0.48, 0.16], 1.5, 0.8, 3.0),
                Snowy | Taiga | Glacier => ([0.92, 0.97, 1.0], 0.7, 0.45, 2.4),
                Swamp | DarkForest => {
                    if daylight < 0.35 {
                        ([0.78, 1.0, 0.36], 0.0, 0.35, 2.6)
                    } else {
                        ([1.0, 0.95, 0.72], 0.3, 0.3, 2.0)
                    }
                }
                Moor => ([0.82, 0.95, 0.55], 0.25, 0.4, 2.4),
                MushroomFields => ([0.88, 0.78, 1.0], 0.2, 0.35, 2.4),
                CrystalFields => ([0.78, 0.56, 1.0], -0.25, 0.4, 2.2),
                VolcanicWastes => ([1.0, 0.50, 0.18], -0.35, 0.4, 2.0),
                GoldenSteppe => ([1.0, 0.90, 0.55], 0.25, 0.5, 2.4),
                FlowerMeadow => ([1.0, 0.96, 0.7], 0.2, 0.45, 2.2),
                _ => {
                    let dry = matches!(colinfo.biome, Desert | Badlands);
                    match self.world.season() {
                        crate::world::Season::Autumn => ([0.88, 0.52, 0.20], 1.4, 0.9, 3.0),
                        crate::world::Season::Winter if !dry => ([0.94, 0.97, 1.0], 0.75, 0.5, 2.4),
                        crate::world::Season::Spring if self.mob_rng.f32() < 0.45 => {
                            ([0.98, 0.86, 0.88], 0.35, 0.7, 2.4)
                        }
                        _ => return,
                    }
                }
            }
        };
        let ang = self.mob_rng.f32() * std::f32::consts::TAU;
        let dist = 2.5 + self.mob_rng.f32() * 12.0;
        let x = p.x + ang.cos() * dist;
        let z = p.z + ang.sin() * dist;
        let y = p.y + (self.mob_rng.f32() - 0.3) * 6.0;
        let (bx, by, bz) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
        if !self.world.is_loaded(bx, bz) || self.world.get_block(bx, by, bz) != AIR {
            return;
        }
        let life = life_base * (0.6 + self.mob_rng.f32() * 0.7);
        let vy = if gravity < 0.0 { 0.35 } else { (self.mob_rng.f32() - 0.3) * 0.5 };
        self.particles.push(Particle {
            pos: Vec3::new(x, y, z),
            vel: Vec3::new(
                (self.mob_rng.f32() - 0.5) * 2.0 * drift,
                vy,
                (self.mob_rng.f32() - 0.5) * 2.0 * drift,
            ),
            life,
            max_life: life,
            color: [col[0], col[1], col[2], 1.0],
            gravity,
        });
        let cap = (400 * pct / 100).max(20);
        if self.particles.len() > cap {
            let excess = self.particles.len() - cap;
            self.particles.drain(0..excess);
        }
    }

    fn update_particles(&mut self, dt: f32) {
        for p in self.particles.iter_mut() {
            p.life -= dt;
            p.vel.y -= p.gravity * dt;
            let nx = p.pos.x + p.vel.x * dt;
            let ny = p.pos.y + p.vel.y * dt;
            let nz = p.pos.z + p.vel.z * dt;
            if is_solid(self.world.get_block(nx.floor() as i32, ny.floor() as i32, nz.floor() as i32)) {
                p.vel = Vec3::new(p.vel.x * 0.3, 0.0, p.vel.z * 0.3);
            } else {
                p.pos = Vec3::new(nx, ny, nz);
            }
        }
        self.particles.retain(|p| p.life > 0.0);
    }

    fn update_chunks(&mut self, dt: f32) {
        let pcx = self.player.pos.x.div_euclid(CHUNK_SIZE as f32) as i32;
        let pcz = self.player.pos.z.div_euclid(CHUNK_SIZE as f32) as i32;
        let r = self.render_dist;
        let keep = r + 2;
        // chunk bookkeeping (unload far chunks + scan for missing ones) is throttled:
        // running the full grid scan + sort + retain every frame was pure overhead
        let cur_chunk = (pcx, pcz);
        let moved = self.last_chunk != Some(cur_chunk);
        self.chunk_scan_timer -= dt;
        let do_scan = moved || self.chunk_scan_timer <= 0.0;
        if do_scan {
            let interval = if self.loading.is_some() { 0.05 } else { 0.15 };
            self.chunk_scan_timer = interval;
            self.last_chunk = Some(cur_chunk);
            if self.world.chunks.len() > 64 {
                self.world.chunks.retain(|&(cx, cz), _| (cx - pcx).abs() <= keep && (cz - pcz).abs() <= keep);
                self.gpu_chunks.retain(|&(cx, cz), _| (cx - pcx).abs() <= keep && (cz - pcz).abs() <= keep);
            }

            // 1) request generation of missing chunks (nearest first, bounded in-flight queue)
            const MAX_GEN_INFLIGHT: usize = 10;
            let mut missing: Vec<(i32, i32, i32)> = Vec::new();
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx * dx + dz * dz > r * r + 1 {
                        continue;
                    }
                    let (cx, cz) = (pcx + dx, pcz + dz);
                    if !self.world.chunks.contains_key(&(cx, cz)) && !self.gen_inflight.contains(&(cx, cz)) {
                        missing.push((dx * dx + dz * dz, cx, cz));
                    }
                }
            }
            missing.sort_unstable();
            for &(_, cx, cz) in &missing {
                if self.gen_inflight.len() >= MAX_GEN_INFLIGHT {
                    break;
                }
                self.gen_inflight.insert((cx, cz));
                self.pool.submit_gen(stream::GenJob {
                    world: self.world_id,
                    cx,
                    cz,
                    seed: self.world.seed,
                    edits: self.world.edits.get(&(cx, cz)).cloned(),
                });
            }
        }

        // 2) collect generated chunks (bounded per frame so uploads never spike)
        for _ in 0..10 {
            match self.pool.gen_rx.try_recv() {
                Ok(res) => {
                    if res.world != self.world_id {
                        continue; // stale result from a previous world
                    }
                    self.gen_inflight.remove(&(res.cx, res.cz));
                    if self.world.chunks.contains_key(&(res.cx, res.cz)) {
                        continue;
                    }
                    let dx = res.cx - pcx;
                    let dz = res.cz - pcz;
                    if dx * dx + dz * dz > (r + 3) * (r + 3) {
                        continue;
                    }
                    self.world.chunks.insert((res.cx, res.cz), res.chunk);
                    // neighbours may have been meshed without this chunk: remesh them
                    for (nx, nz) in [(res.cx - 1, res.cz), (res.cx + 1, res.cz), (res.cx, res.cz - 1), (res.cx, res.cz + 1)] {
                        if let Some(n) = self.world.chunks.get_mut(&(nx, nz)) {
                            n.dirty = true;
                        }
                    }
                }
                Err(_) => break,
            }
        }

        // 3) hand dirty chunks to the mesher thread (nearest first, bounded in-flight queue)
        const MAX_MESH_INFLIGHT: usize = 8;
        let mut dirty: Vec<(i32, i32, i32)> = Vec::new();
        for (&(cx, cz), ch) in self.world.chunks.iter() {
            if ch.dirty && !self.mesh_inflight.contains(&(cx, cz)) {
                let dx = cx - pcx;
                let dz = cz - pcz;
                if dx * dx + dz * dz <= r * r + 1 {
                    dirty.push((dx * dx + dz * dz, cx, cz));
                }
            }
        }
        dirty.sort_unstable();
        for &(_, cx, cz) in &dirty {
            if self.mesh_inflight.len() >= MAX_MESH_INFLIGHT {
                break;
            }
            // hand over the 3x3 block arrays; the worker assembles the padded snapshot itself
            let mut neighbors: [Option<Vec<u8>>; 9] = Default::default();
            for dz in -1..=1i32 {
                for dx in -1..=1i32 {
                    neighbors[((dz + 1) * 3 + (dx + 1)) as usize] =
                        self.world.chunks.get(&(cx + dx, cz + dz)).map(|c| c.blocks.clone());
                }
            }
            if let Some(ch) = self.world.chunks.get_mut(&(cx, cz)) {
                ch.dirty = false;
            }
            self.mesh_inflight.insert((cx, cz));
            self.pool.submit_mesh(stream::MeshJob { world: self.world_id, cx, cz, neighbors });
        }

        // 4) collect finished meshes and upload them to the GPU
        for _ in 0..6 {
            match self.pool.mesh_rx.try_recv() {
                Ok(res) => {
                    if res.world != self.world_id {
                        continue; // stale result from a previous world
                    }
                    self.mesh_inflight.remove(&(res.cx, res.cz));
                    if self.world.chunks.contains_key(&(res.cx, res.cz)) {
                        self.upload_mesh(res.cx, res.cz, res.mesh);
                    }
                }
                Err(_) => break,
            }
        }
    }

    fn upload_mesh(&mut self, cx: i32, cz: i32, data: MeshData) {
        let mut bounds: Option<([f32; 3], [f32; 3])> = None;
        let mut grow = |p: [f32; 3]| {
            match &mut bounds {
                None => bounds = Some((p, p)),
                Some((mn, mx)) => {
                    for i in 0..3 {
                        mn[i] = mn[i].min(p[i]);
                        mx[i] = mx[i].max(p[i]);
                    }
                }
            }
        };
        for v in data.opaque_v.iter().chain(data.water_v.iter()) {
            grow(v.pos);
        }
        let entry = self.gpu_chunks.entry((cx, cz)).or_default();
        entry.bounds = bounds;
        entry.opaque = if data.opaque_i.is_empty() {
            None
        } else {
            let vb = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("chunk_vb"),
                contents: bytemuck::cast_slice(&data.opaque_v),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let ib = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("chunk_ib"),
                contents: bytemuck::cast_slice(&data.opaque_i),
                usage: wgpu::BufferUsages::INDEX,
            });
            Some(GpuMesh { vb, ib, count: data.opaque_i.len() as u32, shadow_count: data.shadow_i.min(data.opaque_i.len() as u32) })
        };
        entry.water = if data.water_i.is_empty() {
            None
        } else {
            let vb = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("water_vb"),
                contents: bytemuck::cast_slice(&data.water_v),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let ib = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("water_ib"),
                contents: bytemuck::cast_slice(&data.water_i),
                usage: wgpu::BufferUsages::INDEX,
            });
            Some(GpuMesh { vb, ib, count: data.water_i.len() as u32, shadow_count: 0 })
        };
    }

    // ---------------- rendering ----------------

    fn render(&mut self) {
        if self.size.0 == 0 || self.size.1 == 0 {
            return;
        }
        self.last_wait_ms = 0.0;
        let wait_start = Instant::now();
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost) | Err(wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            Err(wgpu::SurfaceError::OutOfMemory) => {
                log::error!("surface out of memory");
                return;
            }
            Err(_) => return,
        };
        let t_tex = wait_start.elapsed().as_secs_f32();
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());

        let (w, h) = (self.size.0 as f32, self.size.1 as f32);

        // camera: first-person while playing, slow cinematic orbit over the world in menus/loading
        let cinematic = self.in_menu || self.loading.is_some();
        let (eye, forward, fov) = if cinematic {
            let center = self.player.pos;
            let ang = self.tick * 0.045 + 0.6;
            let radius = 36.0f32;
            let eye = Vec3::new(
                center.x + ang.cos() * radius,
                center.y + 24.0 + (self.tick * 0.11).sin() * 2.0,
                center.z + ang.sin() * radius,
            );
            let dir = (center + Vec3::new(0.0, 3.0, 0.0) - eye).normalize_or_zero();
            (eye, dir, 64.0f32.to_radians())
        } else {
            let right = self.player.right();
            let bp = self.player.walk_phase;
            let bob_x = bp.sin() * 0.028 * self.player.view_bob;
            // smooth cosine bob (no cusp at the bottom of the step, unlike abs(sin))
            let bob_y = (0.5 - 0.5 * (bp * 2.0).cos()) * 0.042 * self.player.view_bob;
            let eye = self.player.eye() + right * bob_x + Vec3::new(0.0, -bob_y, 0.0);
            let zoomed = self.player.held().map_or(false, |s| s.id == items::ITEM_SPYGLASS) && self.mouse_right;
            (eye, self.player.forward(), if zoomed { 28.0f32.to_radians() } else { 72.0f32.to_radians() })
        };
        let proj = Mat4::perspective_rh(fov, self.aspect, 0.06, 800.0);
        let view_m = Mat4::look_to_rh(eye, forward, Vec3::Y);
        let view_proj = proj * view_m;
        let inv_view_proj = view_proj.inverse();

        let nether = self.world.dimension == Dimension::Nether;
        let end = self.world.dimension == Dimension::End;
        let aether = self.world.dimension == Dimension::Aether;
        let dark_dim = nether || end;
        let sun_dir = if nether {
            Vec3::new(-0.35, 0.80, 0.45).normalize()
        } else if end {
            Vec3::new(0.35, 0.72, 0.2).normalize()
        } else if aether {
            Vec3::new(0.25, 0.85, 0.35).normalize()
        } else {
            self.world.sun_dir()
        };
        let daylight = if nether {
            0.72
        } else if end {
            0.42
        } else if aether {
            0.95
        } else {
            self.world.daylight()
        };
        let precip = if dark_dim || aether { 0.0 } else { self.world.precipitation_intensity() };
        let flash = if dark_dim { 0.0 } else { self.lightning_flash.clamp(0.0, 1.0) };
        let daylight_sh = (daylight * (1.0 - 0.35 * precip) + flash * 0.55).clamp(0.0, 1.4);
        let shadows_on = self.audio.settings().graphics_shadows() && !end;
        let shadow_vp = {
            let ldir = sun_dir.normalize_or_zero();
            if shadows_on && !dark_dim && ldir.y > 0.03 {
                let c = Vec3::new(self.player.pos.x.floor(), self.player.pos.y.floor(), self.player.pos.z.floor());
                let up = if ldir.y.abs() > 0.98 { Vec3::Z } else { Vec3::Y };
                let eye_l = c + ldir * 100.0;
                let lv = Mat4::look_to_rh(eye_l, -ldir, up);
                let lp = Mat4::orthographic_rh(-36.0, 36.0, -36.0, 36.0, 20.0, 220.0);
                lp * lv
            } else {
                Mat4::IDENTITY
            }
        };
        let mut fog_color = if nether {
            [0.30, 0.07, 0.04]
        } else if end {
            [0.055, 0.025, 0.10]
        } else if aether {
            [0.58, 0.76, 0.96]
        } else {
            fog_color_for(&sun_dir, daylight)
        };
        let mut fog_start = if dark_dim { (self.render_dist as f32 * 16.0) * 0.16 } else { (self.render_dist as f32 * 16.0) * 0.62 };
        let mut fog_end = if dark_dim { (self.render_dist as f32 * 16.0) * 0.78 } else { (self.render_dist as f32 * 16.0) as f32 - 2.0 };
        let underwater = !cinematic && self.player.head_in_water;
        if !dark_dim && precip > 0.0 {
            let dimf = 0.35 + 0.65 * daylight;
            let grey = [0.40 * dimf + flash * 0.45, 0.44 * dimf + flash * 0.47, 0.52 * dimf + flash * 0.52];
            let k = (0.6 * precip).clamp(0.0, 0.6);
            for i in 0..3 {
                fog_color[i] += (grey[i].min(1.0) - fog_color[i]) * k;
            }
            fog_end *= 1.0 - 0.22 * precip;
            let w = self.world.weather();
            if w == crate::world::Weather::Blizzard {
                let dimf = 0.35 + 0.65 * daylight.min(1.0);
                fog_color = [0.72 * dimf, 0.78 * dimf, 0.86 * dimf];
                fog_end *= 0.72;
            } else if w == crate::world::Weather::Hail {
                for c in fog_color.iter_mut() {
                    *c *= 0.86;
                }
            }
        }
        if !dark_dim && !aether && !underwater && self.world.is_foggy() {
            // seasonal fog bank: thick close mist, warm grey in autumn, pale blue in winter
            let dimf = 0.35 + 0.65 * daylight.min(1.0);
            let fc = match self.world.season() {
                crate::world::Season::Winter => [0.74, 0.80, 0.88],
                crate::world::Season::Autumn => [0.68, 0.64, 0.56],
                _ => [0.72, 0.74, 0.78],
            };
            fog_color = [fc[0] * dimf, fc[1] * dimf, fc[2] * dimf];
            fog_start = (self.render_dist as f32 * 16.0) * 0.035;
            fog_end = (self.render_dist as f32 * 16.0) * 0.26;
        }
        if !dark_dim && !aether && !underwater && self.ashfall_left > 0.0 {
            // volcanic ashfall: dim warm-grey haze closing in
            let dimf = 0.35 + 0.65 * daylight.min(1.0);
            fog_color = [0.36 * dimf, 0.30 * dimf, 0.28 * dimf];
            fog_start = (self.render_dist as f32 * 16.0) * 0.06;
            fog_end = (self.render_dist as f32 * 16.0) * 0.40;
        }
        if !dark_dim && !aether && self.sandstorm_left > 0.0 && !underwater {
            let dimf = 0.35 + 0.65 * daylight.min(1.0);
            fog_color = [0.64 * dimf, 0.50 * dimf, 0.30 * dimf];
            fog_start = (self.render_dist as f32 * 16.0) * 0.10;
            fog_end = (self.render_dist as f32 * 16.0) * 0.52;
        }
        if underwater {
            fog_color = [0.06, 0.20, 0.42];
            fog_start = 0.0;
            fog_end = 24.0;
        }

        let preset = self.audio.settings().preset;
        let fancy = preset >= 2;
        let high_fx = preset >= 4;
        let med_fx = preset >= 3;
        let sp = self.shader_params;
        let globals = Globals {
            view_proj: view_proj.to_cols_array_2d(),
            inv_view_proj: inv_view_proj.to_cols_array_2d(),
            cam_pos: [eye.x, eye.y, eye.z, 1.0],
            sun_dir: [sun_dir.x, sun_dir.y, sun_dir.z, 0.0],
            fog_color: [fog_color[0], fog_color[1], fog_color[2], 1.0],
            params: [self.tick, fog_start, fog_end, daylight_sh],
            screen: [w, h, if self.player.night_vision() { 1.0 } else { 0.0 }, if fancy { 1.0 } else { 0.0 }],
            fx: [
                if underwater { 1.0 } else { 0.0 },
                if cinematic { 0.0 } else { (self.player.damage_flash / 0.5).clamp(0.0, 1.0) },
                self.fade,
                if dark_dim || !shadows_on { 0.0 } else { 1.0 }, // shadow map enabled
            ],
            shadow_vp: shadow_vp.to_cols_array_2d(),
            dim: [
                if nether { 1.0 } else if end { 2.0 } else if aether { 3.0 } else { 0.0 },
                precip,
                flash,
                if self.player.held().map_or(false, |s| s.id == items::ITEM_LANTERN) { 1.0 } else { 0.0 },
            ],
            shader0: [sp.bloom, sp.godrays, sp.saturation, sp.contrast],
            shader1: [sp.exposure, sp.vignette, sp.grain, sp.sharpen],
            shader2: [sp.caustics, sp.warmth, sp.wind, sp.waves],
            season: [
                self.world.season_index() as f32,
                self.world.season_progress(),
                if high_fx { 1.0 } else { 0.0 },
                if med_fx { 1.0 } else { 0.0 },
            ],
        };
        self.queue.write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&globals));
        // sun shadow camera: orthographic box around the player, snapped to whole blocks to avoid shimmer
        let sg = Globals {
            view_proj: shadow_vp.to_cols_array_2d(),
            inv_view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            cam_pos: [0.0; 4],
            sun_dir: [sun_dir.x, sun_dir.y, sun_dir.z, 0.0],
            fog_color: [0.0; 4],
            params: [self.tick, 0.0, 0.0, daylight],
            screen: [w, h, 0.0, 0.0],
            fx: [0.0; 4],
            shadow_vp: shadow_vp.to_cols_array_2d(),
            dim: [0.0; 4],
            shader0: [1.0, 1.0, 1.14, 1.05],
            shader1: [1.0; 4],
            shader2: [self.shader_params.caustics, self.shader_params.warmth, self.shader_params.wind, self.shader_params.waves],
            season: [self.world.season_index() as f32, 0.0, 0.0, 0.0],
        };
        self.queue.write_buffer(&self.shadow_globals_buf, 0, bytemuck::bytes_of(&sg));

        // ---- lines: block outline + particles ----
        self.line_scratch.clear();
        if self.playing && !self.inventory_open && !cinematic {
            let hit = self.world.raycast(self.player.eye(), self.player.forward(), 6.0);
            if let Some(h) = hit {
                let e = 0.004f32;
                let x0 = h.block.x as f32 - e;
                let y0 = h.block.y as f32 - e;
                let z0 = h.block.z as f32 - e;
                let x1 = h.block.x as f32 + 1.0 + e;
                let y1 = h.block.y as f32 + 1.0 + e;
                let z1 = h.block.z as f32 + 1.0 + e;
                let t = if self.breaking == Some(h.block) && self.break_progress > 0.0 {
                    1.0
                } else {
                    0.0
                };
                let col = [0.02 + t * 0.3, 0.02 + t * 0.3, 0.02 + t * 0.2, 0.9];
                let corners = [
                    [x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1],
                    [x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1],
                ];
                let edges = [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)];
                for (a, b) in edges {
                    self.line_scratch.push(LineVertex { pos: corners[a], color: col });
                    self.line_scratch.push(LineVertex { pos: corners[b], color: col });
                }
            }
        }
        // skeleton arrows: bright streaks along their velocity with a small fletching cross
        for a in &self.arrows {
            let dir = a.vel.normalize_or_zero();
            let tail = a.pos - dir * 0.6;
            let c = [0.98, 0.92, 0.74, 0.95];
            self.line_scratch.push(LineVertex { pos: a.pos.to_array(), color: c });
            self.line_scratch.push(LineVertex { pos: tail.to_array(), color: c });
            let back = a.pos - dir * 0.5;
            let side = Vec3::new(0.05, 0.05, 0.05);
            self.line_scratch.push(LineVertex { pos: (back + side).to_array(), color: c });
            self.line_scratch.push(LineVertex { pos: (back - side).to_array(), color: c });
        }
        if let Some((a, b, _)) = self.grapple_line {
            let c = [0.82, 0.78, 0.66, 0.95];
            self.line_scratch.push(LineVertex { pos: a.to_array(), color: c });
            self.line_scratch.push(LineVertex { pos: b.to_array(), color: c });
        }
        if let Some(f) = &self.fishing {
            let tip = eye + forward * 0.55 + Vec3::new(0.0, -0.12, 0.0);
            let line_col = [0.82, 0.86, 0.92, 0.85];
            self.line_scratch.push(LineVertex { pos: tip.to_array(), color: line_col });
            self.line_scratch.push(LineVertex { pos: f.bobber.to_array(), color: line_col });
            let b = f.bobber;
            let col = if f.biting { [1.0, 0.32, 0.22, 1.0] } else { [0.92, 0.92, 0.86, 0.95] };
            let s = if f.biting { 0.11 } else { 0.06 };
            let pts = [
                ([b.x - s, b.y, b.z], [b.x + s, b.y, b.z]),
                ([b.x, b.y - s, b.z], [b.x, b.y + s, b.z]),
                ([b.x, b.y, b.z - s], [b.x, b.y, b.z + s]),
            ];
            for (a3, b3) in pts {
                self.line_scratch.push(LineVertex { pos: a3, color: col });
                self.line_scratch.push(LineVertex { pos: b3, color: col });
            }
        }
        for p in &self.particles {
            let a = (p.life / p.max_life).clamp(0.0, 1.0);
            let c = [p.color[0], p.color[1], p.color[2], a];
            let s = 0.045 + 0.03 * (1.0 - a);
            let pos = p.pos.to_array();
            let pts = [
                ([pos[0] - s, pos[1], pos[2]], [pos[0] + s, pos[1], pos[2]]),
                ([pos[0], pos[1] - s, pos[2]], [pos[0], pos[1] + s, pos[2]]),
                ([pos[0], pos[1], pos[2] - s], [pos[0], pos[1], pos[2] + s]),
            ];
            for (a3, b3) in pts {
                self.line_scratch.push(LineVertex { pos: a3, color: c });
                self.line_scratch.push(LineVertex { pos: b3, color: c });
            }
        }
        let line_verts = self.line_scratch.len().min(LINE_CAP);
        if line_verts > 0 {
            self.queue.write_buffer(&self.line_buf, 0, bytemuck::cast_slice(&self.line_scratch[..line_verts]));
        }

        // ---- HUD geometry ----
        self.hud_vp = view_proj;
        self.build_hud(w, h);
        let hud_verts = self.hud.verts.len().min(HUD_CAP);
        if hud_verts > 0 {
            self.queue.write_buffer(&self.hud_buf, 0, bytemuck::cast_slice(&self.hud.verts[..hud_verts]));
        }

        // ---- mobs + dropped item cubes (same vertex format, drawn with the opaque pipeline) ----
        mobs::build_mob_mesh(&self.mobs, &mut self.mob_v, &mut self.mob_i);
        villagers::build_villager_mesh(&self.villagers, &mut self.mob_v, &mut self.mob_i);
        append_item_entities(&self.item_entities, &mut self.mob_v, &mut self.mob_i);
        append_minecarts(&self.minecarts, &mut self.mob_v, &mut self.mob_i);
        append_caravans(&self.caravan, &mut self.mob_v, &mut self.mob_i);
        append_meteors(&self.meteors, &mut self.mob_v, &mut self.mob_i);
        append_remote_players(&self.remote_players, &mut self.mob_v, &mut self.mob_i);
        append_wanderers(&self.wanderers, &mut self.mob_v, &mut self.mob_i);
        append_boats(&self.boats, &mut self.mob_v, &mut self.mob_i);
        append_spell_projectiles(&self.spell_projectiles, &mut self.mob_v, &mut self.mob_i);
        append_thrown_items(&self.thrown, &mut self.mob_v, &mut self.mob_i);
        let mob_v_n = self.mob_v.len().min(MOB_V_CAP);
        let mob_i_n = self.mob_i.len().min(MOB_I_CAP);
        if mob_i_n > 0 {
            self.queue.write_buffer(&self.mob_vb, 0, bytemuck::cast_slice(&self.mob_v[..mob_v_n]));
            self.queue.write_buffer(&self.mob_ib, 0, bytemuck::cast_slice(&self.mob_i[..mob_i_n]));
        }

        // first-person viewmodel (right arm + held item): main pass only
        self.hand_v.clear();
        self.hand_i.clear();
        let show_hand = !cinematic && !self.inventory_open && !self.dead && self.loading.is_none();
        if show_hand {
            let right = self.player.right();
            let up = right.cross(forward);
            let (tick, swing, equip) = (self.tick, self.hand_swing, self.hand_equip);
            let Renderer { player, hand_v, hand_i, .. } = self;
            append_viewmodel(player, tick, swing, equip, hand_v, hand_i, eye, right, up, forward);
        }
        let hand_v_n = self.hand_v.len().min(HAND_V_CAP);
        let hand_i_n = self.hand_i.len().min(HAND_I_CAP);
        if hand_i_n > 0 {
            self.queue.write_buffer(&self.hand_vb, 0, bytemuck::cast_slice(&self.hand_v[..hand_v_n]));
            self.queue.write_buffer(&self.hand_ib, 0, bytemuck::cast_slice(&self.hand_i[..hand_i_n]));
        }

        // ---- frustum planes for chunk culling (main camera and sun shadow ortho box) ----
        let main_planes = frustum_planes(view_proj);
        let sun_up = !dark_dim && sun_dir.y > 0.03;
        let shadow_planes = frustum_planes(shadow_vp);
        let visible = |bounds: Option<([f32; 3], [f32; 3])>, planes: &[[f32; 4]; 6]| -> bool {
            match bounds {
                Some((mn, mx)) => aabb_in_frustum(planes, mn, mx),
                None => true,
            }
        };

        // ---- render pass ----
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        // sun shadow map pass: solid cubes of chunks + mobs/item cubes (depth only);
        // refreshed every other frame (shadows barely move in 33 ms, saves a geometry pass)
        self.shadow_frame = !self.shadow_frame;
        if self.shadow_frame {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow_pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            if sun_up && shadows_on {
                pass.set_pipeline(&self.shadow_pipeline);
                pass.set_bind_group(0, &self.shadow_bind_group, &[]);
                for g in self.gpu_chunks.values() {
                    if let Some(m) = &g.opaque {
                        if m.shadow_count > 0 && visible(g.bounds, &shadow_planes) {
                            pass.set_vertex_buffer(0, m.vb.slice(..));
                            pass.set_index_buffer(m.ib.slice(..), wgpu::IndexFormat::Uint32);
                            pass.draw_indexed(0..m.shadow_count, 0, 0..1);
                        }
                    }
                }
                if mob_i_n > 0 {
                    pass.set_vertex_buffer(0, self.mob_vb.slice(..));
                    pass.set_index_buffer(self.mob_ib.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..mob_i_n as u32, 0, 0..1);
                }
            }
        }
        {
            // the scene renders into an offscreen texture; post-processing writes the swapchain
            let (color_view, resolve_target) = match &self.scene_msaa_view {
                Some(msaa) => (msaa, Some(&self.scene_resolve_view)),
                None => (&self.scene_resolve_view, None),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color_view,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.02, g: 0.03, b: 0.05, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &self.bind_group, &[]);

            // opaque terrain: front-to-back order maximises early-z rejection (big fill-rate win)
            pass.set_pipeline(&self.terrain_opaque);
            let mut order: Vec<(i32, i32, f32)> = Vec::with_capacity(self.gpu_chunks.len());
            for (&(cx, cz), g) in self.gpu_chunks.iter() {
                if let Some(m) = &g.opaque {
                    if visible(g.bounds, &main_planes) {
                        let (bx, bz) = match g.bounds {
                            Some((mn, mx)) => ((mn[0] + mx[0]) * 0.5, (mn[2] + mx[2]) * 0.5),
                            None => (cx as f32 * 16.0 + 8.0, cz as f32 * 16.0 + 8.0),
                        };
                        let dx = bx - eye.x;
                        let dz = bz - eye.z;
                        order.push((cx, cz, dx * dx + dz * dz));
                    }
                }
            }
            order.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
            for (cx, cz, _) in order {
                if let Some(g) = self.gpu_chunks.get(&(cx, cz)) {
                    if let Some(m) = &g.opaque {
                        pass.set_vertex_buffer(0, m.vb.slice(..));
                        pass.set_index_buffer(m.ib.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..m.count, 0, 0..1);
                    }
                }
            }

            // mobs (same pipeline and vertex format as opaque terrain)
            if mob_i_n > 0 {
                pass.set_vertex_buffer(0, self.mob_vb.slice(..));
                pass.set_index_buffer(self.mob_ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mob_i_n as u32, 0, 0..1);
            }

            // first-person viewmodel (arm + held item), drawn with the opaque terrain pipeline
            if hand_i_n > 0 {
                pass.set_vertex_buffer(0, self.hand_vb.slice(..));
                pass.set_index_buffer(self.hand_ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..hand_i_n as u32, 0, 0..1);
            }

            // sky: drawn after opaque geometry, depth-tested LessEqual, so early-z skips every
            // pixel already covered by terrain/mobs (the sky shader only runs on visible sky)
            pass.set_pipeline(&self.sky_pipeline);
            pass.draw(0..3, 0..1);

            // lines
            if line_verts > 0 {
                pass.set_pipeline(&self.line_pipeline);
                pass.set_vertex_buffer(0, self.line_buf.slice(..));
                pass.draw(0..line_verts as u32, 0..1);
            }

            // water (frustum-culled, front-to-back)
            pass.set_pipeline(&self.terrain_water);
            let mut worder: Vec<(i32, i32, f32)> = Vec::new();
            for (&(cx, cz), g) in self.gpu_chunks.iter() {
                if let Some(m) = &g.water {
                    if visible(g.bounds, &main_planes) {
                        let dx = cx as f32 * 16.0 + 8.0 - eye.x;
                        let dz = cz as f32 * 16.0 + 8.0 - eye.z;
                        worder.push((cx, cz, dx * dx + dz * dz));
                    }
                }
            }
            worder.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
            for (cx, cz, _) in worder {
                if let Some(g) = self.gpu_chunks.get(&(cx, cz)) {
                    if let Some(m) = &g.water {
                        pass.set_vertex_buffer(0, m.vb.slice(..));
                        pass.set_index_buffer(m.ib.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..m.count, 0, 0..1);
                    }
                }
            }

            // hud (drawn into the scene so it stays above world geometry, graded by post)
            if hud_verts > 0 {
                pass.set_pipeline(&self.hud_pipeline);
                pass.set_vertex_buffer(0, self.hud_buf.slice(..));
                pass.draw(0..hud_verts as u32, 0..1);
            }
        }
        // 3D player preview (inventory screen): single-sample pass into the resolved scene,
        // drawn after the HUD so the model sits on top of the grey panel, restricted to its viewport.
        if let Some((vx, vy, vw, vh)) = self.preview_rect {
            if vw > 8.0 && vh > 8.0 {
                let mut verts = std::mem::take(&mut self.model_verts);
                let mut idx = std::mem::take(&mut self.model_indices);
                let (hx, hy) = self.preview_hover;
                let yaw = hx.clamp(-1.0, 1.0) * 0.85;
                let head_pitch = (-hy.clamp(-1.0, 1.0)) * 0.5;
                let swing = (self.tick * 1.1).sin() * 0.035;
                build_player_model(yaw, head_pitch, swing, &self.player.inv.armor, &mut verts, &mut idx);
                let n_idx = idx.len().min(1536);
                if n_idx > 0 {
                    self.queue.write_buffer(&self.model_vb, 0, bytemuck::cast_slice(&verts));
                    self.queue.write_buffer(&self.model_ib, 0, bytemuck::cast_slice(&idx[..n_idx]));
                    let target = Vec3::new(0.0, 0.98, 0.0);
                    let eye = Vec3::new(0.0, 1.10, 4.9);
                    let aspect = (vw / vh).max(0.05);
                    let proj = Mat4::perspective_rh(26.0f32.to_radians(), aspect, 0.1, 50.0);
                    let view_m = Mat4::look_to_rh(eye, (target - eye).normalize(), Vec3::Y);
                    let vp = proj * view_m;
                    let mg = Globals {
                        view_proj: vp.to_cols_array_2d(),
                        inv_view_proj: vp.inverse().to_cols_array_2d(),
                        cam_pos: [eye.x, eye.y, eye.z, 1.0],
                        sun_dir: [0.25, 0.85, 0.45, 0.0],
                        fog_color: [0.0, 0.0, 0.0, 1.0],
                        params: [self.tick, 1000.0, 2000.0, 1.0],
                        screen: [w, h, 0.0, 0.0],
                        fx: [0.0; 4],
                        shadow_vp: [[0.0; 4]; 4],
                        dim: [0.0; 4],
                        shader0: [1.0, 1.0, 1.14, 1.05],
                        shader1: [1.0; 4],
                        shader2: [1.0, 0.0, 1.0, 1.0],
                        season: [0.0; 4],
                    };
                    self.queue.write_buffer(&self.model_globals_buf, 0, bytemuck::bytes_of(&mg));
                    {
                        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("model_pass"),
                            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                view: &self.scene_resolve_view,
                                resolve_target: None,
                                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                            })],
                            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                                view: &self.model_depth_view,
                                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                                stencil_ops: None,
                            }),
                            timestamp_writes: None,
                            occlusion_query_set: None,
                        });
                        pass.set_viewport(vx, vy, vw, vh, 0.0, 1.0);
                        pass.set_pipeline(&self.model_pipeline);
                        pass.set_bind_group(0, &self.model_bind_group, &[]);
                        pass.set_vertex_buffer(0, self.model_vb.slice(..));
                        pass.set_index_buffer(self.model_ib.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..n_idx as u32, 0, 0..1);
                    }
                }
                self.model_verts = verts;
                self.model_indices = idx;
            }
        }

        // half-resolution bloom chain: only on HIGH/ULTRA (5 half-res passes are costly)
        if high_fx {
            let bloom_pass = |encoder: &mut wgpu::CommandEncoder, pipeline: &wgpu::RenderPipeline, bg: &wgpu::BindGroup, target: &wgpu::TextureView, label: &'static str| {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(label),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, bg, &[]);
                pass.draw(0..3, 0..1);
            };
            bloom_pass(&mut encoder, &self.bloom_bright_pipeline, &self.scene_plain_bg, &self.bloom_a_view, "bloom_bright");
            bloom_pass(&mut encoder, &self.bloom_h_pipeline, &self.bloom_a_bg, &self.bloom_b_view, "bloom_h1");
            bloom_pass(&mut encoder, &self.bloom_v_pipeline, &self.bloom_b_bg, &self.bloom_a_view, "bloom_v1");
        }

        // post-processing pass to the swapchain (must run outside the main pass borrow)
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("post_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.post_pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_bind_group(1, &self.scene_bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        let t_enc = wait_start.elapsed().as_secs_f32();
        self.queue.submit(Some(encoder.finish()));
        let t_sub = wait_start.elapsed().as_secs_f32();
        frame.present();
        let t_end = wait_start.elapsed().as_secs_f32();
        self.last_wait_ms = t_end * 1000.0;
        if self.smoke_remaining.is_some() {
            self.prof_tex += t_tex * 1000.0;
            self.prof_enc += (t_enc - t_tex) * 1000.0;
            self.prof_sub += (t_sub - t_enc) * 1000.0;
            self.prof_pres += (t_end - t_sub) * 1000.0;
            self.prof_n += 1;
            let mut draws = 0u32;
            let mut indices = 0u32;
            for for_prof_dont_use in std::iter::empty::<()>() { let _ = for_prof_dont_use; }
            for g in self.gpu_chunks.values() {
                if let Some(m) = &g.opaque { draws += 1; indices += m.count; }
                if let Some(m) = &g.water { draws += 1; indices += m.count; }
            }
            self.prof_draws += draws;
            self.prof_indices += indices;
        }
    }

    fn ui_button(&mut self, x: f32, y: f32, w: f32, h: f32, label: &str, action: UiAction, u: f32, primary: bool) {
        let (mx, my) = self.cursor_pos;
        let hovered = mx >= x && mx <= x + w && my >= y && my <= y + h;
        if hovered {
            self.menu_hover = Some(action);
        }
        self.menu_buttons.push((x, y, w, h, action));
        // drop shadow
        self.hud.rect(x + 2.0 * u, y + 4.0 * u, w, h, rgba(0.0, 0.0, 0.0, 0.45));
        let (fill, border) = if hovered {
            (rgba(0.30, 0.50, 0.24, 0.96), rgba(1.0, 1.0, 1.0, 0.95))
        } else if primary {
            (rgba(0.15, 0.25, 0.14, 0.92), rgba(0.76, 0.90, 0.64, 0.70))
        } else {
            (rgba(0.09, 0.10, 0.12, 0.88), rgba(1.0, 1.0, 1.0, 0.30))
        };
        self.hud.rect(x, y, w, h, fill);
        self.hud.frame(x, y, w, h, 2.0 * u, border);
        // left accent bar
        let accent = if hovered || primary { rgba(0.62, 0.85, 0.42, 0.95) } else { rgba(1.0, 1.0, 1.0, 0.22) };
        self.hud.rect(x + 6.0 * u, y + 8.0 * u, 4.0 * u, h - 16.0 * u, accent);
        let scale = 1.9 * u;
        let ty = y + (h - 7.0 * scale) * 0.5;
        self.hud.text_centered(x + w * 0.5 + 4.0 * u, ty, label, scale, rgba(1.0, 1.0, 1.0, 0.97));
    }

    /// Blocky extruded logo text (offset shadows + warm fill).
    fn draw_logo(&mut self, cx: f32, y: f32, text: &str, scale: f32) {
        let w = Hud::text_width(text, scale) - scale;
        let x = cx - w * 0.5;
        self.hud.text(x + scale * 0.55, y + scale * 0.60, text, scale, rgba(0.0, 0.0, 0.0, 0.50));
        self.hud.text(x + scale * 0.28, y + scale * 0.30, text, scale, rgba(0.22, 0.13, 0.04, 0.92));
        self.hud.text(x, y, text, scale, rgba(1.0, 0.94, 0.66, 1.0));
    }

    fn build_loading_hud(&mut self, w: f32, h: f32, u: f32) {
        self.hud.rect(0.0, 0.0, w, h, rgba(0.02, 0.03, 0.05, 0.62));
        // dark gradient bands at the top and bottom edges
        for i in 0..6 {
            let a = 0.05 * (6 - i) as f32;
            self.hud.rect(0.0, i as f32 * 16.0 * u, w, 16.0 * u, rgba(0.0, 0.0, 0.0, a));
            self.hud.rect(0.0, h - (i as f32 + 1.0) * 16.0 * u, w, 16.0 * u, rgba(0.0, 0.0, 0.0, a));
        }
        let log_scale = 6.2 * u;
        self.draw_logo(w * 0.5, h * 0.24, "MAINCRAFTRUST", log_scale);
        self.hud.text_centered(w * 0.5, h * 0.24 + log_scale * 8.4, "RUST + WGPU VOXEL SANDBOX", 1.7 * u, rgba(0.88, 0.93, 1.0, 0.9));

        let (target, loaded, meshed) = self.chunk_progress();
        let progress = (((loaded + meshed) as f32) / ((target * 2).max(1)) as f32).clamp(0.0, 1.0);
        let bw = 460.0 * u;
        let bh = 16.0 * u;
        let bx = w * 0.5 - bw * 0.5;
        let by = h * 0.60;
        self.hud.rect(bx - 4.0 * u, by - 4.0 * u, bw + 8.0 * u, bh + 8.0 * u, rgba(0.0, 0.0, 0.0, 0.55));
        self.hud.frame(bx - 4.0 * u, by - 4.0 * u, bw + 8.0 * u, bh + 8.0 * u, 1.5 * u, rgba(1.0, 1.0, 1.0, 0.35));
        self.hud.rect(bx, by, bw * progress, bh, rgba(0.48, 0.76, 0.33, 0.96));
        self.hud.rect(bx, by, bw * progress, bh * 0.4, rgba(1.0, 1.0, 1.0, 0.16)); // gloss
        let status = format!(
            "GENERATING WORLD  {}%   CHUNKS {}/{}   MESHES {}/{}",
            (progress * 100.0).round() as i32,
            loaded,
            target,
            meshed,
            target
        );
        self.hud.text_centered(w * 0.5, by - 30.0 * u, &status, 1.4 * u, rgba(1.0, 1.0, 1.0, 0.92));
        let tip = LOADING_TIPS[((self.tick / 3.0) as usize) % LOADING_TIPS.len()];
        self.hud.text_centered(w * 0.5, by + 38.0 * u, tip, 1.35 * u, rgba(1.0, 0.88, 0.45, 0.92));
        self.hud.text_centered(w * 0.5, h - 30.0 * u, "V0.2  -  MAIN CRAFTRUST", 1.1 * u, rgba(0.62, 0.66, 0.72, 0.85));
    }

    fn build_lan_hud(&mut self, w: f32, h: f32, u: f32) {
        self.hud.rect(0.0, 0.0, w, h, rgba(0.02, 0.03, 0.06, 0.62));
        self.draw_logo(w * 0.5, h * 0.12, "MULTIPLAYER", 4.0 * u);
        let bw = 420.0 * u;
        let bx = w * 0.5 - bw * 0.5;
        let mut y = h * 0.34;
        self.hud.text_centered(w * 0.5, y, "JOIN A LAN GAME  -  TYPE HOST IP:PORT", 1.2 * u, rgba(0.86, 0.92, 1.0, 0.9));
        y += 24.0 * u;
        self.hud.rect(bx, y, bw, 36.0 * u, rgba(0.05, 0.06, 0.09, 0.92));
        self.hud.frame(bx, y, bw, 36.0 * u, 1.5 * u, rgba(0.75, 0.90, 0.65, 0.85));
        let addr = format!("{}_", self.lan_addr);
        self.hud.text(bx + 10.0 * u, y + 9.0 * u, &addr, 1.35 * u, rgba(1.0, 1.0, 1.0, 0.95));
        y += 36.0 * u + 14.0 * u;
        self.ui_button(bx, y, bw, 38.0 * u, "JOIN", UiAction::LanJoin, u, true);
        y += 38.0 * u + 8.0 * u;
        self.ui_button(bx, y, bw, 36.0 * u, "BACK", UiAction::LanBack, u, false);
        y += 36.0 * u + 18.0 * u;
        self.hud.text_centered(w * 0.5, y, "HOST: ESC PAUSE MENU -> OPEN TO LAN", 1.1 * u, rgba(0.86, 0.90, 0.96, 0.85));
        if let Some(err) = &self.lan_error {
            self.hud.text_centered(w * 0.5, y + 22.0 * u, err, 1.1 * u, rgba(1.0, 0.55, 0.45, 0.95));
        }
        self.hud.text_centered(w * 0.5, h - 34.0 * u, "ENTER: JOIN   -   ESC: BACK   -   BACKSPACE: DELETE", 1.05 * u, rgba(0.75, 0.80, 0.88, 0.85));
    }

    fn build_menu_hud(&mut self, w: f32, h: f32, u: f32) {
        // tint + darker bands for readability
        self.hud.rect(0.0, 0.0, w, h, rgba(0.02, 0.03, 0.06, 0.24));
        for i in 0..8 {
            let a = 0.042 * (8 - i) as f32;
            self.hud.rect(0.0, i as f32 * 14.0 * u, w, 14.0 * u, rgba(0.0, 0.0, 0.0, a));
        }
        self.hud.rect(0.0, h * 0.58, w, h * 0.42, rgba(0.0, 0.0, 0.0, 0.26));

        let log_scale = 6.8 * u;
        self.draw_logo(w * 0.5, h * 0.10, "MAINCRAFTRUST", log_scale);
        self.hud.text_centered(w * 0.5, h * 0.10 + log_scale * 8.4, "RUST + WGPU VOXEL SANDBOX", 1.7 * u, rgba(0.88, 0.93, 1.0, 0.9));
        // splash text
        let splashes = ["12 BIOMES!", "NOW WITH WATER FLOW!", "60 FPS VOXELS!", "MOBS INCLUDED!", "100% PROCEDURAL!"];
        let sp = splashes[((self.tick * 0.6) as usize) % splashes.len()];
        self.hud.text_centered(w * 0.5, h * 0.10 + log_scale * 10.4, sp, 1.45 * u, rgba(1.0, 0.86, 0.30, 0.95));

        let bw = 320.0 * u;
        let bh = 38.0 * u;
        let gap = 8.0 * u;
        let bx = w * 0.5 - bw * 0.5;
        let mut by = h * 0.36;
        let info = if self.loaded_from_save {
            format!("SAVED WORLD  -  SEED {}  -  {} MOBS", self.world.seed, self.mobs.len())
        } else {
            format!("FRESH WORLD  -  SEED {}", self.world.seed)
        };
        self.hud.text_centered(w * 0.5, by - 22.0 * u, &info, 1.2 * u, rgba(0.86, 0.90, 0.96, 0.78));
        self.ui_button(bx, by, bw, bh, "PLAY", UiAction::Play, u, true);
        by += bh + gap;
        self.ui_button(bx, by, bw, bh, "NEW WORLD", UiAction::NewWorld, u, false);
        by += bh + gap;
        self.ui_button(bx, by, bw, bh, "WORLDS", UiAction::OpenWorlds, u, false);
        by += bh + gap;
        self.ui_button(bx, by, bw, bh, "MULTIPLAYER (LAN)", UiAction::OpenLan, u, false);
        by += bh + gap;
        self.ui_button(bx, by, bw, bh, "MODS", UiAction::OpenMods, u, false);
        by += bh + gap;
        self.ui_button(bx, by, bw, bh, "SETTINGS", UiAction::OpenSettings, u, false);
        by += bh + gap;
        self.ui_button(bx, by, bw, bh, "CHARACTER", UiAction::OpenSkin, u, false);
        by += bh + gap;
        self.ui_button(bx, by, bw, bh, "QUIT", UiAction::Quit, u, false);

        self.hud.text_centered(
            w * 0.5,
            h - 50.0 * u,
            "WASD MOVE  -  SPACE JUMP  -  SHIFT SNEAK  -  LMB BREAK  -  RMB PLACE  -  E INVENTORY  -  ESC PAUSE",
            1.15 * u,
            rgba(0.88, 0.92, 0.97, 0.85),
        );
        self.hud.text_centered(w * 0.5, h - 28.0 * u, "V0.2  -  ENTER: PLAY  -  N: NEW WORLD  -  W: WORLDS  -  O: MODS  -  S: SETTINGS  -  M: MUTE", 1.1 * u, rgba(0.70, 0.74, 0.80, 0.80));
    }

    /// Character editor: live 3D preview on the left, colour swatches for skin/hair/shirt/pants/shoes.
    fn build_skin_editor_hud(&mut self, w: f32, h: f32, u: f32) {
        self.hud.rect(0.0, 0.0, w, h, rgba(0.02, 0.03, 0.06, 0.34));
        let pad = 16.0 * u;
        let pw = 760.0 * u;
        let ph = 420.0 * u;
        let px0 = (w - pw) * 0.5;
        let py0 = (h - ph) * 0.5;
        self.mc_panel(px0, py0, pw, ph, u);
        let dark = rgba(0.20, 0.20, 0.20, 1.0);
        self.hud.text(px0 + pad, py0 + 13.0 * u, "CHARACTER EDITOR", 1.7 * u, dark);

        // preview
        let pvx = px0 + pad + 4.0 * u;
        let pvy = py0 + 48.0 * u;
        let pvw = 230.0 * u;
        let pvh = 330.0 * u;
        self.mc_slot_bg(pvx, pvy, pvw, pvh, u, false);
        self.preview_rect = Some((pvx, pvy, pvw, pvh));
        let (mx, my) = self.cursor_pos;
        self.preview_hover = ((mx - (pvx + pvw * 0.5)) / (pvw * 0.5), (my - (pvy + pvh * 0.5)) / (pvh * 0.5));
        self.hud.text_centered(pvx + pvw * 0.5, pvy + pvh + 6.0 * u, "MOVE CURSOR TO TURN", 0.95 * u, dark);

        // swatch rows
        let rows = ["SKIN", "HAIR", "SHIRT", "PANTS", "SHOES"];
        let current = [self.skin.skin, self.skin.hair, self.skin.shirt, self.skin.pants, self.skin.shoes];
        let sx0 = pvx + pvw + 22.0 * u;
        let sw = 28.0 * u;
        let sgap = 4.0 * u;
        let row_h = 52.0 * u;
        let sy0 = py0 + 52.0 * u;
        for (row, label) in rows.iter().enumerate() {
            let y = sy0 + row as f32 * row_h;
            self.hud.text(sx0, y + 8.0 * u, label, 1.1 * u, dark);
            let pal = atlas::skin_palette(row);
            for (i, &c) in pal.iter().enumerate() {
                let x = sx0 + 64.0 * u + i as f32 * (sw + sgap);
                let hovered = mx >= x && mx <= x + sw && my >= y && my <= y + sw;
                let col = [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0];
                // slot-like frame behind the swatch
                self.hud.rect(x - 2.0 * u, y - 2.0 * u, sw + 4.0 * u, sw + 4.0 * u, rgba(0.22, 0.22, 0.22, 0.95));
                self.hud.rect(x, y, sw, sw, col);
                self.hud.frame(x, y, sw, sw, 1.0 * u, rgba(0.0, 0.0, 0.0, 0.45));
                if current[row] == c {
                    self.hud.frame(x - 2.5 * u, y - 2.5 * u, sw + 5.0 * u, sw + 5.0 * u, 2.5 * u, rgba(1.0, 1.0, 1.0, 0.98));
                } else if hovered {
                    self.hud.frame(x - 1.5 * u, y - 1.5 * u, sw + 3.0 * u, sw + 3.0 * u, 1.5 * u, rgba(1.0, 1.0, 1.0, 0.65));
                }
                self.ui_slots.push((x - 2.0 * u, y - 2.0 * u, sw + 4.0 * u, sw + 4.0 * u, UiSlot::SkinColor(row as u8, i as u8)));
            }
        }
        // DONE button
        let bw = 150.0 * u;
        let bh = 36.0 * u;
        let bx = px0 + pw - pad - bw;
        let by = py0 + ph - pad - bh;
        let hovered = mx >= bx && mx <= bx + bw && my >= by && my <= by + bh;
        self.hud.rect(bx, by, bw, bh, if hovered { rgba(0.30, 0.50, 0.24, 0.96) } else { rgba(0.36, 0.36, 0.36, 0.96) });
        self.hud.frame(bx, by, bw, bh, 2.0 * u, if hovered { rgba(1.0, 1.0, 1.0, 0.95) } else { rgba(0.92, 0.92, 0.92, 0.55) });
        self.hud.text_centered(bx + bw * 0.5, by + (bh - 7.0 * 1.6 * u) * 0.5, "DONE", 1.6 * u, rgba(1.0, 1.0, 1.0, 0.97));
        self.ui_slots.push((bx, by, bw, bh, UiSlot::SkinDone));

        self.hud.text_centered(w * 0.5, py0 + ph + 14.0 * u, "CLICK A SWATCH TO RECOLOUR THE CHARACTER   -   ESC: BACK", 1.15 * u, rgba(1.0, 1.0, 1.0, 0.9));
    }

    /// Draw one volume slider row (label, track, fill, knob, percent) and register its hit rect.
    fn sound_slider(&mut self, x: f32, y: f32, w: f32, label: &str, ch: VolumeChannel, u: f32) {
        let row_h = 26.0 * u;
        let track_h = 8.0 * u;
        let ty = y + (row_h - track_h) * 0.5;
        let val = self.audio.settings().get(ch).clamp(0.0, 1.0);
        let muted = self.audio.settings().muted;
        let text_col = if muted { rgba(0.65, 0.66, 0.70, 0.9) } else { rgba(0.92, 0.95, 1.0, 0.95) };
        self.hud.text(x, y + 5.0 * u, label, 1.25 * u, text_col);
        let tx = x + 96.0 * u;
        let tw = (w - 96.0 * u - 62.0 * u).max(40.0 * u);
        self.hud.rect(tx, ty, tw, track_h, rgba(0.0, 0.0, 0.0, 0.55));
        self.hud.frame(tx, ty, tw, track_h, 1.0 * u, rgba(1.0, 1.0, 1.0, 0.28));
        let fill = if muted { rgba(0.45, 0.47, 0.50, 0.9) } else { rgba(0.55, 0.80, 0.38, 0.95) };
        self.hud.rect(tx, ty, tw * val, track_h, fill);
        let kx = tx + tw * val;
        let ks = 14.0 * u;
        let kx0 = (kx - ks * 0.5).clamp(tx - ks * 0.5, tx + tw - ks * 0.5);
        let ky0 = ty + track_h * 0.5 - ks * 0.5;
        self.hud.rect(kx0, ky0, ks, ks, rgba(1.0, 1.0, 1.0, 0.96));
        self.hud.frame(kx0, ky0, ks, ks, 1.0 * u, rgba(0.0, 0.0, 0.0, 0.7));
        let pct = format!("{}%", (val * 100.0).round() as i32);
        self.hud.text(tx + tw + 12.0 * u, y + 5.0 * u, &pct, 1.25 * u, text_col);
        self.pause_sliders.push((tx, y, tw, row_h, ch));
    }

    fn slider_at(&self, x: f32, y: f32) -> Option<VolumeChannel> {
        let pad = 10.0;
        self.pause_sliders
            .iter()
            .find(|(sx, sy, sw, sh, _)| x >= *sx - pad && x <= *sx + *sw + pad && y >= *sy && y <= *sy + *sh)
            .map(|s| s.4)
    }

    fn apply_sound_drag(&mut self, mx: f32, ch: VolumeChannel) {
        let Some((sx, _, sw, _, _)) = self.pause_sliders.iter().find(|s| s.4 == ch).copied() else { return };
        let v = ((mx - sx) / sw.max(1.0)).clamp(0.0, 1.0);
        if (self.audio.settings().get(ch) - v).abs() > 0.002 {
            self.audio.set_volume(ch, v);
        }
    }

    fn pause_mini(&mut self, x: f32, y: f32, w: f32, h: f32, label: &str, slot: UiSlot, u: f32) {
        let (mx, my) = self.cursor_pos;
        let hovered = mx >= x && mx <= x + w && my >= y && my <= y + h;
        self.hud.rect(x, y, w, h, if hovered { rgba(0.30, 0.50, 0.24, 0.95) } else { rgba(0.10, 0.12, 0.15, 0.9) });
        self.hud.frame(x, y, w, h, 1.0 * u, if hovered { rgba(1.0, 1.0, 1.0, 0.9) } else { rgba(1.0, 1.0, 1.0, 0.35) });
        let sc = 1.15 * u;
        let tw = Hud::text_width(label, sc) - sc;
        self.hud.text(x + (w - tw) * 0.5, y + (h - 7.0 * sc) * 0.5, label, sc, rgba(1.0, 1.0, 1.0, 0.95));
        self.ui_slots.push((x, y, w, h, slot));
    }

    fn worlds_button(&mut self, x: f32, y: f32, w: f32, h: f32, label: &str, slot: UiSlot, u: f32) {
        let (mx, my) = self.cursor_pos;
        let hovered = mx >= x && mx <= x + w && my >= y && my <= y + h;
        self.hud.rect(x, y, w, h, if hovered { rgba(0.30, 0.50, 0.24, 0.95) } else { rgba(0.12, 0.14, 0.17, 0.92) });
        self.hud.frame(x, y, w, h, 1.0 * u, if hovered { rgba(1.0, 1.0, 1.0, 0.9) } else { rgba(1.0, 1.0, 1.0, 0.35) });
        let sc = 1.2 * u;
        let tw = Hud::text_width(label, sc) - sc;
        self.hud.text(x + (w - tw) * 0.5, y + (h - 7.0 * sc) * 0.5, label, sc, rgba(1.0, 1.0, 1.0, 0.95));
        self.ui_slots.push((x, y, w, h, slot));
    }

    fn add_xp(&mut self, amount: f32) {
        let gained = self.player.add_xp(amount);
        if gained > 0 {
            self.toast = Some((format!("LEVEL UP! LV {} - +{} SKILL POINT", self.player.level, gained), 2.6));
            self.audio.play(Sfx::Craft, None);
            self.spawn_particles_at(self.player.pos + Vec3::new(0.0, 1.0, 0.0), atlas::t::GOLD_BLOCK, 14);
        }
        if self.player.level >= 5 {
            self.ach("level");
        }
    }

    fn click_skill_up(&mut self, k: u8) {
        let ki = k as usize;
        if ki >= crate::player::SKILL_COUNT {
            return;
        }
        if self.player.skill_points == 0 {
            self.toast = Some(("NO SKILL POINTS".into(), 1.2));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        if self.player.skills[ki] >= crate::player::SKILL_MAX {
            self.toast = Some(("SKILL MAXED".into(), 1.2));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        self.player.skills[ki] += 1;
        self.player.skill_points -= 1;
        self.ach("skill");
        self.audio.play(Sfx::Craft, None);
    }

    fn build_skills_hud(&mut self, w: f32, h: f32, u: f32) {
        self.hud.rect(0.0, 0.0, w, h, rgba(0.0, 0.0, 0.0, 0.55));
        let pad = 16.0 * u;
        let pw = 660.0 * u;
        let row_h = 44.0 * u;
        let row_gap = 5.0 * u;
        let ph = pad + 74.0 * u + crate::player::SKILL_COUNT as f32 * (row_h + row_gap) + pad;
        let px0 = (w - pw) * 0.5;
        let py0 = (h - ph) * 0.5;
        self.mc_panel(px0, py0, pw, ph, u);
        self.hud.text(
            px0 + pad,
            py0 + 10.0 * u,
            &format!("SKILLS  -  LEVEL {}  -  SKILL POINTS {}", self.player.level, self.player.skill_points),
            1.6 * u,
            rgba(0.22, 0.22, 0.22, 1.0),
        );
        // xp progress bar
        let need = crate::player::Player::xp_needed(self.player.level);
        let frac = (self.player.xp / need.max(1.0)).clamp(0.0, 1.0);
        let bx = px0 + pad;
        let by = py0 + 38.0 * u;
        let bw = pw - pad * 2.0;
        let bh = 14.0 * u;
        self.hud.rect(bx, by, bw, bh, rgba(0.16, 0.18, 0.20, 0.95));
        self.hud.rect(bx + 1.0 * u, by + 1.0 * u, (bw - 2.0 * u) * frac, bh - 2.0 * u, rgba(0.36, 0.78, 0.30, 0.95));
        self.hud.text(
            bx + 6.0 * u,
            by + 1.0 * u,
            &format!("XP {:.0} / {:.0}", self.player.xp, need),
            0.95 * u,
            rgba(1.0, 1.0, 1.0, 0.95),
        );
        let mut y = by + bh + 12.0 * u;
        let rw = pw - pad * 2.0;
        for k in 0..crate::player::SKILL_COUNT {
            let lvl = self.player.skills[k];
            let maxed = lvl >= crate::player::SKILL_MAX;
            let can = self.player.skill_points > 0 && !maxed;
            self.hud.rect(px0 + pad, y, rw, row_h, rgba(0.0, 0.0, 0.0, 0.16));
            self.hud.frame(px0 + pad, y, rw, row_h, 1.0 * u, rgba(0.0, 0.0, 0.0, 0.3));
            self.hud.text(px0 + pad + 10.0 * u, y + 6.0 * u, crate::player::SKILL_NAMES[k], 1.25 * u, rgba(0.12, 0.12, 0.16, 1.0));
            let pip = format!("{}/{}", lvl, crate::player::SKILL_MAX);
            self.hud.text(px0 + pad + 150.0 * u, y + 6.0 * u, &pip, 1.15 * u, rgba(0.30, 0.18, 0.46, 1.0));
            self.hud.text(px0 + pad + 200.0 * u, y + 8.0 * u, crate::player::SKILL_DESCS[k], 0.98 * u, rgba(0.24, 0.24, 0.28, 0.95));
            if maxed {
                self.hud.text(px0 + pw - pad - 54.0 * u, y + 12.0 * u, "MAX", 1.05 * u, rgba(0.45, 0.30, 0.12, 0.95));
            } else {
                self.pause_mini(px0 + pw - pad - 34.0 * u, y + 9.0 * u, 26.0 * u, 26.0 * u, "+", UiSlot::SkillUp(k as u8), u);
            }
            y += row_h + row_gap;
        }
        self.hud.text_centered(w * 0.5, py0 + ph + 14.0 * u, "P / ESC: CLOSE", 1.15 * u, rgba(1.0, 1.0, 1.0, 0.9));
    }

    fn build_achievements_hud(&mut self, w: f32, h: f32, u: f32) {
        self.hud.rect(0.0, 0.0, w, h, rgba(0.0, 0.0, 0.0, 0.55));
        let done = crate::achievements::LIST.iter().filter(|a| self.world.has_achievement(a.key)).count();
        let pw = 780.0 * u;
        let ph = 560.0 * u;
        let px0 = (w - pw) * 0.5;
        let py0 = (h - ph) * 0.5;
        self.mc_panel(px0, py0, pw, ph, u);
        self.hud.text(px0 + 16.0 * u, py0 + 12.0 * u, &format!("ACHIEVEMENTS  {}/{}", done, crate::achievements::LIST.len()), 1.7 * u, rgba(0.22, 0.22, 0.22, 1.0));
        let col_w = (pw - 36.0 * u) * 0.5;
        for (i, a) in crate::achievements::LIST.iter().enumerate() {
            let col = i % 2;
            let row = i / 2;
            let x = px0 + 16.0 * u + col as f32 * (col_w + 6.0 * u);
            let y = py0 + 44.0 * u + row as f32 * 43.0 * u;
            let got = self.world.has_achievement(a.key);
            self.hud.rect(x, y, col_w, 38.0 * u, if got { rgba(0.13, 0.36, 0.14, 1.0) } else { rgba(0.30, 0.30, 0.34, 1.0) });
            self.hud.text(x + 8.0 * u, y + 6.0 * u, &format!("{} {}", if got { "[X]" } else { "[ ]" }, a.name), 1.25 * u, if got { rgba(0.85, 1.0, 0.72, 1.0) } else { rgba(0.86, 0.86, 0.9, 0.9) });
            self.hud.text(x + 8.0 * u, y + 22.0 * u, a.desc, 0.95 * u, rgba(0.82, 0.84, 0.88, 0.85));
        }
        self.hud.text_centered(w * 0.5, py0 + ph + 14.0 * u, "L / ESC: CLOSE", 1.15 * u, rgba(1.0, 1.0, 1.0, 0.9));
    }

    fn build_settings_hud(&mut self, w: f32, h: f32, u: f32) {
        self.hud.rect(0.0, 0.0, w, h, rgba(0.02, 0.03, 0.06, 0.62));
        self.draw_logo(w * 0.5, h * 0.07, "SETTINGS", 4.2 * u);
        let bw = 400.0 * u;
        let bx = w * 0.5 - bw * 0.5;
        let mut y = h * 0.20;
        self.hud.text_centered(w * 0.5, y, "SOUND  -  M: MUTE", 1.15 * u, rgba(0.85, 0.90, 0.97, 0.9));
        y += 20.0 * u;
        self.sound_slider(bx, y, bw, "MASTER", VolumeChannel::Master, u);
        y += 28.0 * u;
        self.sound_slider(bx, y, bw, "SFX", VolumeChannel::Sfx, u);
        y += 28.0 * u;
        self.sound_slider(bx, y, bw, "MUSIC", VolumeChannel::Music, u);
        y += 34.0 * u;
        self.hud.text_centered(w * 0.5, y, &format!("GRAPHICS  -  {} FPS  -  POTATO MODE FOR OLD PCs", self.fps.round() as i32), 1.15 * u, rgba(0.85, 0.90, 0.97, 0.9));
        let gbh = 24.0 * u;
        y += 22.0 * u;
        let gtxt = rgba(0.92, 0.95, 1.0, 0.95);
        let s = *self.audio.settings();
        let mut row = |hud: &mut Hud, label: &str, value: &str, sl: UiSlot, sr: UiSlot| {
            let _ = (hud, label, value, sl, sr);
        };
        let _ = &mut row;
        let row_h = 30.0 * u;
        self.hud.text(bx, y + 7.0 * u, "PRESET", 1.15 * u, rgba(1.0, 0.92, 0.6, 0.95));
        self.pause_mini(bx + 150.0 * u, y, 30.0 * u, gbh, "-", UiSlot::GraphicsPresetDown, u);
        self.hud.text_centered(bx + 250.0 * u, y + 7.0 * u, s.preset_name(), 1.15 * u, rgba(1.0, 0.92, 0.6, 0.95));
        self.pause_mini(bx + 350.0 * u, y, 30.0 * u, gbh, "+", UiSlot::GraphicsPresetUp, u);
        y += row_h;
        self.hud.text(bx, y + 7.0 * u, "DISTANCE", 1.15 * u, gtxt);
        self.pause_mini(bx + 150.0 * u, y, 30.0 * u, gbh, "-", UiSlot::GraphicsRdDown, u);
        self.hud.text_centered(bx + 245.0 * u, y + 7.0 * u, &format!("{} CHUNKS", self.render_dist), 1.15 * u, gtxt);
        self.pause_mini(bx + 320.0 * u, y, 30.0 * u, gbh, "+", UiSlot::GraphicsRdUp, u);
        y += row_h;
        self.hud.text(bx, y + 7.0 * u, "SCALE", 1.15 * u, gtxt);
        self.pause_mini(bx + 150.0 * u, y, 30.0 * u, gbh, "-", UiSlot::GraphicsScaleDown, u);
        self.hud.text_centered(bx + 245.0 * u, y + 7.0 * u, &format!("{:.0}%", s.graphics_scale() * 100.0), 1.15 * u, gtxt);
        self.pause_mini(bx + 320.0 * u, y, 30.0 * u, gbh, "+", UiSlot::GraphicsScaleUp, u);
        y += row_h;
        self.hud.text(bx, y + 7.0 * u, "MSAA", 1.15 * u, gtxt);
        self.pause_mini(bx + 150.0 * u, y, 30.0 * u, gbh, "-", UiSlot::GraphicsMsaaDown, u);
        self.hud.text_centered(bx + 245.0 * u, y + 7.0 * u, &format!("{}X (NEXT RUN)", s.graphics_msaa()), 1.0 * u, gtxt);
        self.pause_mini(bx + 320.0 * u, y, 30.0 * u, gbh, "+", UiSlot::GraphicsMsaaUp, u);
        y += row_h;
        self.hud.text(bx, y + 7.0 * u, "SHADOWS", 1.15 * u, gtxt);
        self.pause_mini(bx + 150.0 * u, y, 54.0 * u, gbh, if s.shadows { "ON" } else { "OFF" }, UiSlot::GraphicsShadows, u);
        self.hud.text(bx + 220.0 * u, y + 7.0 * u, "PARTICLES", 1.15 * u, gtxt);
        self.pause_mini(bx + 320.0 * u, y, 30.0 * u, gbh, "-", UiSlot::GraphicsParticlesDown, u);
        self.pause_mini(bx + 380.0 * u, y, 30.0 * u, gbh, "+", UiSlot::GraphicsParticlesUp, u);
        y += row_h;
        self.hud.text(bx, y + 7.0 * u, "FPS LIMIT", 1.15 * u, gtxt);
        self.pause_mini(bx + 150.0 * u, y, 30.0 * u, gbh, "-", UiSlot::GraphicsFpsDown, u);
        let fps_txt = match s.graphics_fps_limit() { 0 => "VSYNC".to_string(), n if n >= 1000 => "UNLIMITED".to_string(), n => format!("{} FPS", n) };
        self.hud.text_centered(bx + 250.0 * u, y + 7.0 * u, &fps_txt, 1.15 * u, gtxt);
        self.pause_mini(bx + 350.0 * u, y, 30.0 * u, gbh, "+", UiSlot::GraphicsFpsUp, u);
        y += row_h + 14.0 * u;
        self.worlds_button(w * 0.5 - 90.0 * u, y, 180.0 * u, 36.0 * u, "BACK", UiSlot::SettingsBack, u);
        self.hud.text_centered(w * 0.5, h - 28.0 * u, "ALL GRAPHICS CHANGES APPLY LIVE EXCEPT MSAA   -   ESC: BACK", 1.1 * u, rgba(0.80, 0.84, 0.90, 0.85));
    }

    fn build_mods_hud(&mut self, w: f32, h: f32, u: f32) {
        self.hud.rect(0.0, 0.0, w, h, rgba(0.02, 0.03, 0.06, 0.68));
        self.draw_logo(w * 0.5, h * 0.06, "MODS", 4.2 * u);
        let dir = crate::mods::mods_directory();
        self.hud.text_centered(w * 0.5, h * 0.15, &format!("FOLDER: {}/   (mod.json in subfolders or single *.json)", dir), 1.05 * u, rgba(0.78, 0.82, 0.88, 0.85));
        let entries = crate::mods::entries();
        let rw = 900.0 * u;
        let px0 = w * 0.5 - rw * 0.5;
        let row_h = 52.0 * u;
        let gap = 7.0 * u;
        let mut y = h * 0.20;
        if entries.is_empty() {
            self.hud.text_centered(w * 0.5, y + 20.0 * u, "NO MODS FOUND - CREATE mods/my_mod/mod.json", 1.35 * u, rgba(0.86, 0.88, 0.92, 0.9));
            y += 52.0 * u;
        }
        for (i, e) in entries.iter().enumerate() {
            self.hud.rect(px0, y, rw, row_h, rgba(0.05, 0.06, 0.08, 0.82));
            self.hud.frame(
                px0, y, rw, row_h, 1.0 * u,
                if e.error.is_some() { rgba(0.95, 0.38, 0.32, 0.95) } else if e.enabled { rgba(0.62, 0.85, 0.42, 0.85) } else { rgba(1.0, 1.0, 1.0, 0.22) },
            );
            self.hud.text(px0 + 10.0 * u, y + 6.0 * u, &format!("{}  v{}  ({})", e.name, e.version, e.id), 1.35 * u, rgba(1.0, 0.94, 0.70, 0.95));
            let meta = if let Some(err) = &e.error {
                format!("ERROR: {}", err)
            } else {
                let mut m = format!("{} ITEMS  {} BLOCKS  {} RECIPES  {} LOOT", e.item_count, e.block_count, e.recipe_count, e.loot_count);
                if !e.description.is_empty() { m.push_str("  -  "); m.push_str(&e.description); }
                m
            };
            let col = if e.error.is_some() { rgba(1.0, 0.62, 0.55, 0.95) } else { rgba(0.82, 0.86, 0.92, 0.85) };
            self.hud.text(px0 + 10.0 * u, y + 25.0 * u, &meta, 0.95 * u, col);
            let bw2 = 92.0 * u;
            let bh2 = 30.0 * u;
            let by2 = y + (row_h - bh2) * 0.5;
            if e.error.is_none() {
                self.worlds_button(px0 + rw - 10.0 * u - bw2, by2, bw2, bh2, if e.enabled { "DISABLE" } else { "ENABLE" }, UiSlot::ModToggle(i), u);
                self.worlds_button(px0 + rw - 10.0 * u - bw2 * 2.0 - 6.0 * u, by2, 34.0 * u, bh2, "^", UiSlot::ModUp(i), u);
                self.worlds_button(px0 + rw - 10.0 * u - bw2 * 2.0 - 6.0 * u - 40.0 * u, by2, 34.0 * u, bh2, "v", UiSlot::ModDown(i), u);
                let state = if e.enabled { "ENABLED" } else { "DISABLED" };
                self.hud.text(px0 + rw - 10.0 * u - bw2 * 2.0 - 100.0 * u, y + 16.0 * u, state, 1.05 * u, if e.enabled { rgba(0.68, 0.95, 0.50, 0.95) } else { rgba(0.72, 0.74, 0.78, 0.9) });
            }
            y += row_h + gap;
        }
        let bw2 = 160.0 * u;
        let bh2 = 38.0 * u;
        self.worlds_button(w * 0.5 - bw2 * 0.5, y + 8.0 * u, bw2, bh2, "BACK", UiSlot::ModsBack, u);
        self.hud.text_centered(w * 0.5, h - 26.0 * u, "TOGGLE / REORDER CHANGES APPLY ON NEXT RESTART   -   ESC: BACK", 1.1 * u, rgba(0.80, 0.84, 0.90, 0.85));
    }

    fn build_worlds_hud(&mut self, w: f32, h: f32, u: f32) {
        self.hud.rect(0.0, 0.0, w, h, rgba(0.02, 0.03, 0.06, 0.58));
        self.draw_logo(w * 0.5, h * 0.07, "WORLDS", 4.4 * u);
        let rw = 860.0 * u;
        let px0 = w * 0.5 - rw * 0.5;
        let row_h = 54.0 * u;
        let gap = 8.0 * u;
        let mut y = h * 0.19;
        let count = crate::world::SAVE_SLOTS;
        for sl in 0..count {
            let meta = self.world_slots.get(sl).and_then(|m| m.clone());
            let active = sl == self.current_slot;
            self.hud.rect(px0, y, rw, row_h, rgba(0.05, 0.06, 0.08, 0.80));
            self.hud.frame(
                px0,
                y,
                rw,
                row_h,
                1.0 * u,
                if active { rgba(0.62, 0.85, 0.42, 0.9) } else { rgba(1.0, 1.0, 1.0, 0.25) },
            );
            self.hud.text(
                px0 + 12.0 * u,
                y + 8.0 * u,
                &format!("SLOT {}{}", sl + 1, if active { "  (ACTIVE)" } else { "" }),
                1.45 * u,
                rgba(1.0, 0.94, 0.70, 0.95),
            );
            let bw2 = 110.0 * u;
            let bh2 = 34.0 * u;
            let by2 = y + (row_h - bh2) * 0.5;
            match meta {
                Some(m) => {
                    let dayf = (m.time.rem_euclid(DAY_LENGTH) / DAY_LENGTH) * 24.0;
                    let info = format!(
                        "SEED {}  -  {}  -  DAY {}  {:02}:{:02}  -  HP {:.0}  -  {:.1} MB",
                        m.seed,
                        match m.dimension { Dimension::Nether => "NETHER", Dimension::End => "END", Dimension::Aether => "AETHER", _ => "OVERWORLD" },
                        (m.time / DAY_LENGTH) as i64,
                        dayf as i32,
                        (dayf.fract() * 60.0) as i32,
                        m.health,
                        m.size as f32 / 1_048_576.0
                    );
                    self.hud.text(px0 + 12.0 * u, y + 29.0 * u, &info, 1.05 * u, rgba(0.85, 0.90, 0.97, 0.85));
                    let del_label = if self.worlds_delete_armed == Some(sl) { "SURE?" } else { "DELETE" };
                    self.worlds_button(px0 + rw - 12.0 * u - bw2, by2, bw2, bh2, del_label, UiSlot::WorldDelete(sl), u);
                    self.worlds_button(px0 + rw - 12.0 * u - bw2 * 2.0 - 8.0 * u, by2, bw2, bh2, "LOAD", UiSlot::WorldLoad(sl), u);
                }
                None => {
                    self.hud.text(px0 + 12.0 * u, y + 29.0 * u, "EMPTY SLOT", 1.05 * u, rgba(0.60, 0.64, 0.70, 0.8));
                    self.worlds_button(px0 + rw - 12.0 * u - bw2, by2, bw2, bh2, "NEW", UiSlot::WorldNew(sl), u);
                }
            }
            y += row_h + gap;
        }
        let bw2 = 160.0 * u;
        let bh2 = 38.0 * u;
        self.worlds_button(w * 0.5 - bw2 * 0.5, y + 10.0 * u, bw2, bh2, "BACK", UiSlot::WorldsBack, u);
        self.hud.text_centered(w * 0.5, h - 28.0 * u, "LOAD / NEW / DELETE (CLICK TWICE)   -   ESC: BACK", 1.15 * u, rgba(0.80, 0.84, 0.90, 0.85));
    }

    fn build_death_hud(&mut self, w: f32, h: f32, u: f32) {
        let t = (self.death_timer / 0.9).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - t) * (1.0 - t);
        // dark red-tinted vignette that fades in
        self.hud.rect(0.0, 0.0, w, h, rgba(0.26, 0.02, 0.02, 0.25 + 0.55 * ease));
        self.hud.rect(0.0, 0.0, w, h * 0.16, rgba(0.0, 0.0, 0.0, 0.22 * ease));
        self.hud.rect(0.0, h * 0.84, w, h * 0.16, rgba(0.0, 0.0, 0.0, 0.22 * ease));
        // title with a large shadow
        let title_sc = 5.2 * u * (0.86 + 0.14 * ease);
        let ty = h * 0.28;
        let tw = Hud::text_width("YOU DIED", title_sc) - title_sc;
        let tx = w * 0.5 - tw * 0.5;
        self.hud.text(tx + title_sc * 0.55, ty + title_sc * 0.60, "YOU DIED", title_sc, rgba(0.0, 0.0, 0.0, 0.55 * ease));
        self.hud.text(tx, ty, "YOU DIED", title_sc, rgba(1.0, 0.22, 0.18, 1.0));
        self.hud.text_centered(w * 0.5, h * 0.28 + 5.2 * u * 7.0 + 22.0 * u, "YOUR ITEMS ARE DROPPED WHERE YOU FELL", 1.35 * u, rgba(1.0, 0.80, 0.72, 0.92));
        let day = (self.world.time / DAY_LENGTH) as i64 + 1;
        self.hud.text_centered(
            w * 0.5,
            h * 0.28 + 5.2 * u * 7.0 + 46.0 * u,
            &format!("DAY {}  -  LEVEL {}", day, self.player.level),
            1.1 * u,
            rgba(0.90, 0.78, 0.75, 0.80),
        );
        let bw = 360.0 * u;
        let bh = 42.0 * u;
        let gap = 10.0 * u;
        let bx = w * 0.5 - bw * 0.5;
        let mut by = h * 0.58;
        self.ui_button(bx, by, bw, bh, "RESPAWN", UiAction::DeathRespawn, u, true);
        by += bh + gap;
        self.ui_button(bx, by, bw, bh, "QUIT TO MENU", UiAction::DeathToMenu, u, false);
        self.hud.text_centered(w * 0.5, h - 34.0 * u, "ENTER: RESPAWN   -   ESC: MAIN MENU", 1.1 * u, rgba(1.0, 0.90, 0.86, 0.85));
    }

    fn respawn_after_death(&mut self) {
        if !self.dead {
            return;
        }
        self.dead = false;
        self.death_timer = 0.0;
        self.player.respawn();
        self.return_to_overworld_spawn();
        self.capture_cursor_inner();
        self.fade = 1.0;
        self.hand_equip = 1.0;
        self.audio.play(Sfx::UiClick, None);
    }

    fn build_pause_hud(&mut self, w: f32, h: f32, u: f32) {
        self.hud.rect(0.0, 0.0, w, h, rgba(0.02, 0.03, 0.05, 0.55));
        self.draw_logo(w * 0.5, h * 0.10, "PAUSED", 4.2 * u);
        let bw = 360.0 * u;
        let bh = 38.0 * u;
        let gap = 8.0 * u;
        let bx = w * 0.5 - bw * 0.5;
        let mut by = h * 0.19;
        self.ui_button(bx, by, bw, bh, "RESUME", UiAction::Resume, u, true);
        by += bh + gap;
        let lan_label = if self.net_is_host() { "CLOSE LAN" } else { "OPEN TO LAN" };
        self.ui_button(bx, by, bw, bh, lan_label, UiAction::ToggleLan, u, false);
        by += bh + gap;
        self.ui_button(bx, by, bw, bh, "SAVE & QUIT TO MENU", UiAction::SaveToMenu, u, false);
        by += bh + gap;
        self.ui_button(bx, by, bw, bh, "QUIT GAME", UiAction::Quit, u, false);
        let mut lan_note = false;
        if let Some(NetSession::Host { host }) = self.net.as_ref() {
            self.hud.text_centered(
                w * 0.5,
                by + bh + 6.0 * u,
                &format!("LAN OPEN: {}:{}  -  PLAYERS {}", host.ip, host.port, host.player_count()),
                1.15 * u,
                rgba(0.65, 0.95, 0.85, 0.95),
            );
            lan_note = true;
        }

        // sound controls: three draggable sliders (MASTER / SFX / MUSIC) + mute hint
        let sy = by + bh + if lan_note { 20.0 * u } else { 14.0 * u };
        self.hud.text_centered(w * 0.5, sy, "SOUND  -  PRESS M TO MUTE", 1.15 * u, rgba(0.85, 0.90, 0.97, 0.9));
        let row_h = 26.0 * u;
        let mut y = sy + 20.0 * u;
        self.sound_slider(bx, y, bw, "MASTER", VolumeChannel::Master, u);
        y += row_h + 2.0 * u;
        self.sound_slider(bx, y, bw, "SFX", VolumeChannel::Sfx, u);
        y += row_h + 2.0 * u;
        self.sound_slider(bx, y, bw, "MUSIC", VolumeChannel::Music, u);
        y += row_h;
        if self.audio.settings().muted {
            self.hud.text_centered(w * 0.5, y + 6.0 * u, "MUTED - PRESS M TO UNMUTE", 1.15 * u, rgba(1.0, 0.55, 0.45, 0.95));
            y += 16.0 * u;
        }
        // graphics: presets + live performance controls
        let gy = y + 4.0 * u;
        self.hud.text_centered(w * 0.5, gy, &format!("GRAPHICS  -  {} FPS", self.fps.round() as i32), 1.1 * u, rgba(0.85, 0.90, 0.97, 0.9));
        let gbh = 19.0 * u;
        let mut grow = gy + 16.0 * u;
        let gtxt = rgba(0.92, 0.95, 1.0, 0.95);
        let s = *self.audio.settings();
        self.hud.text(bx, grow + 4.0 * u, "PRESET", 1.0 * u, rgba(1.0, 0.92, 0.6, 0.95));
        self.pause_mini(bx + 116.0 * u, grow, 24.0 * u, gbh, "-", UiSlot::GraphicsPresetDown, u);
        self.hud.text_centered(bx + 190.0 * u, grow + 4.0 * u, s.preset_name(), 1.0 * u, rgba(1.0, 0.92, 0.6, 0.95));
        self.pause_mini(bx + 260.0 * u, grow, 24.0 * u, gbh, "+", UiSlot::GraphicsPresetUp, u);
        grow += gbh + 2.0 * u;
        self.hud.text(bx, grow + 4.0 * u, "DISTANCE", 1.0 * u, gtxt);
        self.pause_mini(bx + 116.0 * u, grow, 24.0 * u, gbh, "-", UiSlot::GraphicsRdDown, u);
        self.hud.text_centered(bx + 187.0 * u, grow + 4.0 * u, &format!("{} CHUNKS", self.render_dist), 1.0 * u, gtxt);
        self.pause_mini(bx + 232.0 * u, grow, 24.0 * u, gbh, "+", UiSlot::GraphicsRdUp, u);
        grow += gbh + 2.0 * u;
        self.hud.text(bx, grow + 4.0 * u, "SCALE", 1.0 * u, gtxt);
        self.pause_mini(bx + 116.0 * u, grow, 24.0 * u, gbh, "-", UiSlot::GraphicsScaleDown, u);
        self.hud.text_centered(bx + 187.0 * u, grow + 4.0 * u, &format!("{:.0}%", s.graphics_scale() * 100.0), 1.0 * u, gtxt);
        self.pause_mini(bx + 232.0 * u, grow, 24.0 * u, gbh, "+", UiSlot::GraphicsScaleUp, u);
        grow += gbh + 2.0 * u;
        self.hud.text(bx, grow + 4.0 * u, "MSAA", 1.0 * u, gtxt);
        self.pause_mini(bx + 116.0 * u, grow, 24.0 * u, gbh, "-", UiSlot::GraphicsMsaaDown, u);
        self.hud.text_centered(bx + 187.0 * u, grow + 4.0 * u, &format!("{}X", s.graphics_msaa()), 1.0 * u, gtxt);
        self.pause_mini(bx + 232.0 * u, grow, 24.0 * u, gbh, "+", UiSlot::GraphicsMsaaUp, u);
        self.hud.text(bx + 264.0 * u, grow + 4.0 * u, "NEXT RUN", 0.72 * u, rgba(0.65, 0.68, 0.74, 0.9));
        grow += gbh + 2.0 * u;
        self.hud.text(bx, grow + 4.0 * u, "SHADOWS", 1.0 * u, gtxt);
        self.pause_mini(bx + 116.0 * u, grow, 44.0 * u, gbh, if s.shadows { "ON" } else { "OFF" }, UiSlot::GraphicsShadows, u);
        self.hud.text(bx + 170.0 * u, grow + 4.0 * u, "PARTICLES", 1.0 * u, gtxt);
        self.pause_mini(bx + 244.0 * u, grow, 24.0 * u, gbh, "-", UiSlot::GraphicsParticlesDown, u);
        self.hud.text_centered(bx + 286.0 * u, grow + 4.0 * u, &format!("{}%", s.graphics_particles()), 1.0 * u, gtxt);
        self.pause_mini(bx + 316.0 * u, grow, 24.0 * u, gbh, "+", UiSlot::GraphicsParticlesUp, u);
        grow += gbh + 2.0 * u;
        self.hud.text(bx, grow + 4.0 * u, "FPS LIMIT", 1.0 * u, gtxt);
        self.pause_mini(bx + 116.0 * u, grow, 24.0 * u, gbh, "-", UiSlot::GraphicsFpsDown, u);
        let fps_txt = match s.graphics_fps_limit() { 0 => "VSYNC".to_string(), n if n >= 1000 => "UNLIMITED".to_string(), n => format!("{} FPS", n) };
        self.hud.text_centered(bx + 190.0 * u, grow + 4.0 * u, &fps_txt, 1.0 * u, gtxt);
        self.pause_mini(bx + 260.0 * u, grow, 24.0 * u, gbh, "+", UiSlot::GraphicsFpsUp, u);
        if s.auto_perf {
            self.hud.text(bx + 292.0 * u, grow + 4.0 * u, "AUTO-PERF", 0.72 * u, rgba(0.68, 0.95, 0.50, 0.9));
        }
        y = grow + gbh;
        let lines = [
            "WASD MOVE   SPACE JUMP   DOUBLE SPACE / F FLY   SHIFT SNEAK   CTRL SPRINT   C FLY DOWN",
            "LMB BREAK   RMB PLACE   MMB PICK BLOCK   E INVENTORY   1-9 / WHEEL HOTBAR   F3 DEBUG",
            "ESC RESUME   M MUTE   K SHADER PACK   WORLD IS SAVED AUTOMATICALLY",
        ];
        for (i, line) in lines.iter().enumerate() {
            self.hud.text_centered(w * 0.5, y + 22.0 * u + i as f32 * 20.0 * u, line, 1.15 * u, rgba(0.86, 0.88, 0.92, 0.95));
        }
        self.hud.text_centered(w * 0.5, h - 30.0 * u, "V0.2  -  RUST + WGPU", 1.1 * u, rgba(0.6, 0.62, 0.68, 0.8));
    }

    /// Item icon + stack count + durability bar inside a square slot.
    fn draw_stack_icon(&mut self, x: f32, y: f32, slot: f32, u: f32, st: ItemStack, show_count: bool) {
        let p = items::item_props(st.id);
        let inset = 5.0 * u;
        self.hud.tile(x + inset, y + inset, slot - inset * 2.0, slot - inset * 2.0, p.tile, rgba(1.0, 1.0, 1.0, 1.0));
        if st.ench != 0 {
            self.hud.rect(x + inset + 1.0 * u, y + inset + 1.0 * u, 6.0 * u, 6.0 * u, rgba(0.72, 0.45, 1.0, 0.95));
        }
        if !show_count {
            return;
        }
        if st.count > 1 {
            let txt = format!("{}", st.count);
            let sc = 1.25 * u;
            let tw = Hud::text_width(&txt, sc) - sc;
            self.hud.text_shadow(x + slot - tw - 3.0 * u, y + slot - 10.5 * u, &txt, sc, rgba(1.0, 1.0, 1.0, 1.0));
        }
        if p.max_stack == 1 && st.dur > 0 {
            let max = if let Some((_, tier)) = p.tool {
                items::TIER_DURABILITY[tier as usize] as f32
            } else if let Some((kind, tier)) = items::armor_info(st.id) {
                items::armor_durability(tier, kind) as f32
            } else if st.id == items::ITEM_BOW {
                items::BOW_DURABILITY as f32
            } else if st.id == items::ITEM_CROSSBOW {
                items::CROSSBOW_DURABILITY as f32
            } else if st.id == items::ITEM_DAGGER {
                items::DAGGER_DURABILITY as f32
            } else if st.id == items::ITEM_BATTLEAXE {
                items::BATTLEAXE_DURABILITY as f32
            } else if st.id == items::ITEM_SPEAR {
                items::SPEAR_DURABILITY as f32
            } else if st.id == items::ITEM_HAMMER {
                items::HAMMER_DURABILITY as f32
            } else if st.id == items::ITEM_SHIELD {
                items::SHIELD_DURABILITY as f32
            } else if st.id == items::ITEM_GOLEM_HAMMER {
                items::GOLEM_HAMMER_DURABILITY as f32
            } else if st.id == items::ITEM_STEEL_SWORD { items::STEEL_SWORD_DUR as f32
            } else if st.id == items::ITEM_GEM_SWORD { items::GEM_SWORD_DUR as f32
            } else if st.id == items::ITEM_HALBERD { items::HALBERD_DUR as f32
            } else if st.id == items::ITEM_RAPIER { items::RAPIER_DUR as f32
            } else if st.id == items::ITEM_STAFF { items::STAFF_DUR as f32
            } else if st.id == items::ITEM_TOWER_SHIELD { items::TOWER_SHIELD_DUR as f32
            } else if st.id == items::ITEM_SPIKED_CLUB { items::SPIKED_CLUB_DUR as f32
            } else if st.id == items::ITEM_METEOR_BLADE { items::METEOR_BLADE_DUR as f32
            } else if st.id == items::ITEM_CRYSTAL_BLADE { items::CRYSTAL_BLADE_DUR as f32
            } else if st.id == items::ITEM_FROST_CLEAVER { items::FROST_CLEAVER_DUR as f32
            } else if st.id == items::ITEM_VENOM_BLADE { items::VENOM_BLADE_DUR as f32
            } else if st.id == items::ITEM_FISHING_ROD { items::FISHING_ROD_DURABILITY as f32
            } else if st.id == items::ITEM_AETHER_BLADE { items::AETHER_BLADE_DUR as f32
            } else if st.id == items::ITEM_GRAPPLING_HOOK { items::GRAPPLING_HOOK_DUR as f32
            } else if st.id == items::ITEM_SCYTHE { items::SCYTHE_DUR as f32
            } else if st.id == items::ITEM_WAR_MAUL { items::WAR_MAUL_DUR as f32
            } else if st.id == items::ITEM_DIAMOND_DRILL { items::DRILL_DUR as f32
            } else if st.id == items::ITEM_KATANA { items::KATANA_DUR as f32
            } else if st.id == items::ITEM_PIKE { items::PIKE_DUR as f32
            } else if st.id == items::ITEM_FLAX_MACE { items::FLAX_MACE_DUR as f32
            } else if st.id == items::ITEM_FROST_DAGGER { items::FROST_DAGGER_DUR as f32
            } else if st.id == items::ITEM_TITAN_MAUL { items::TITAN_MAUL_DUR as f32
            } else if st.id == items::ITEM_SOULBLADE { items::SOULBLADE_DUR as f32
            } else if st.id == items::ITEM_CHAMPION_BLADE { items::CHAMPION_BLADE_DUR as f32
            } else if st.id == items::ITEM_FISHING_NET { items::FISHING_NET_DUR as f32
            } else if st.id == items::ITEM_TRIDENT { items::TRIDENT_DUR as f32
            } else if st.id == items::ITEM_BOOMERANG { items::BOOMERANG_DUR as f32
            } else if st.id == items::ITEM_DRAGONBONE_GREATSWORD { items::DRAGONBONE_GREATSWORD_DUR as f32
            } else {
                0.0
            };
            if max > 0.0 {
                let frac = (st.dur as f32 / max).clamp(0.0, 1.0);
                let bw = slot - 12.0 * u;
                let bx = x + 6.0 * u;
                let by = y + slot - 7.5 * u;
                self.hud.rect(bx, by, bw, 4.0 * u, rgba(0.0, 0.0, 0.0, 0.75));
                let col = if frac > 0.5 {
                    rgba(0.35, 0.85, 0.30, 1.0)
                } else if frac > 0.2 {
                    rgba(0.95, 0.80, 0.25, 1.0)
                } else {
                    rgba(0.95, 0.30, 0.25, 1.0)
                };
                self.hud.rect(bx, by, bw * frac, 4.0 * u, col);
            }
        }
    }

    fn stack_label(&self, st: ItemStack) -> String {
        let p = items::item_props(st.id);
        let mut s = p.name.to_string();
        if st.count > 1 {
            s.push_str(&format!(" x{}", st.count));
        }
        if let Some((_, tier)) = p.tool {
            let max = items::TIER_DURABILITY[tier as usize];
            s.push_str(&format!(" - DURABILITY {}/{}", st.dur, max));
        } else if let Some((kind, tier)) = items::armor_info(st.id) {
            let max = items::armor_durability(tier, kind);
            s.push_str(&format!(" - DURABILITY {}/{}", st.dur, max));
        } else if st.id == items::ITEM_BOW {
            s.push_str(&format!(" - DURABILITY {}/{}", st.dur, items::BOW_DURABILITY));
        } else if st.id == items::ITEM_SOULBLADE {
            s.push_str(&format!(" - DURABILITY {}/{}", st.dur, items::SOULBLADE_DUR));
        } else if st.id == items::ITEM_CHAMPION_BLADE {
            s.push_str(&format!(" - DURABILITY {}/{}", st.dur, items::CHAMPION_BLADE_DUR));
        } else if st.id == items::ITEM_TRIDENT {
            s.push_str(&format!(" - DURABILITY {}/{}", st.dur, items::TRIDENT_DUR));
        } else if st.id == items::ITEM_BOOMERANG {
            s.push_str(&format!(" - DURABILITY {}/{}", st.dur, items::BOOMERANG_DUR));
        } else if st.id == items::ITEM_DRAGONBONE_GREATSWORD {
            s.push_str(&format!(" - DURABILITY {}/{}", st.dur, items::DRAGONBONE_GREATSWORD_DUR));
        }
        if st.ench != 0 {
            s.push_str(&format!(" - {}", items::enchant_summary(st.ench)));
        }
        s
    }

    /// Classic Minecraft-style grey window with a light/dark bevel.
    fn mc_panel(&mut self, x: f32, y: f32, w: f32, h: f32, u: f32) {
        let o = 2.0 * u;
        self.hud.rect(x - o, y - o, w + 2.0 * o, h + 2.0 * o, rgba(0.04, 0.04, 0.04, 0.92));
        self.hud.rect(x, y, w, h, rgba(0.60, 0.60, 0.60, 0.98));
        let l = 2.0 * u;
        let light = rgba(0.88, 0.88, 0.88, 0.95);
        let dark = rgba(0.34, 0.34, 0.34, 0.95);
        self.hud.rect(x, y, w, l, light);
        self.hud.rect(x, y, l, h, light);
        self.hud.rect(x, y + h - l, w, l, dark);
        self.hud.rect(x + w - l, y + l, l, h - l, dark);
        self.hud.rect(x + l, y + l, w - 2.0 * l, 1.0 * u, rgba(0.52, 0.52, 0.52, 0.6));
    }

    /// Inset inventory slot (dark top/left, light bottom/right), Minecraft style.
    fn mc_slot_bg(&mut self, x: f32, y: f32, w: f32, h: f32, u: f32, hovered: bool) {
        let fill = if hovered { rgba(0.52, 0.52, 0.52, 0.98) } else { rgba(0.33, 0.33, 0.33, 0.98) };
        self.hud.rect(x, y, w, h, fill);
        let l = 1.5 * u;
        let dark = rgba(0.15, 0.15, 0.15, 0.95);
        let light = rgba(0.82, 0.82, 0.82, 0.95);
        self.hud.rect(x, y, w, l, dark);
        self.hud.rect(x, y, l, h, dark);
        self.hud.rect(x, y + h - l, w, l, light);
        self.hud.rect(x + w - l, y, l, h, light);
    }

    /// A clickable slot with hover highlight and tooltip tracking.
    fn ui_slot(&mut self, x: f32, y: f32, w: f32, h: f32, u: f32, slot: UiSlot, stack: Option<ItemStack>, show_count: bool) {
        let (mx, my) = self.cursor_pos;
        let hovered = mx >= x && mx <= x + w && my >= y && my <= y + h;
        self.mc_slot_bg(x, y, w, h, u, hovered);
        if let Some(st) = stack {
            self.draw_stack_icon(x, y, w, u, st, show_count);
            if hovered {
                self.ui_hover_label = Some(self.stack_label(st));
            }
        }
        self.ui_slots.push((x, y, w, h, slot));
    }

    fn build_creative_ui(&mut self, w: f32, h: f32, u: f32) {
        let blocks = placeable();
        let cols = 9usize;
        let total_rows = (blocks.len() + cols - 1) / cols;
        let islot = 42.0 * u;
        let igap = 2.0 * u;
        let step = islot + igap;
        let pad = 14.0 * u;
        // keep the catalog inside the window: scrollable page of rows that always fits
        let max_rows = (((h * 0.68) / step).floor() as usize).clamp(4, 12);
        let vis_rows = total_rows.min(max_rows);
        let max_scroll = total_rows.saturating_sub(vis_rows);
        if self.creative_scroll > max_scroll {
            self.creative_scroll = max_scroll;
        }
        let start_row = self.creative_scroll;
        let pw = cols as f32 * step - igap + 2.0 * pad;
        let ph = vis_rows as f32 * step - igap + 26.0 * u + 2.0 * pad;
        let px0 = (w - pw) * 0.5;
        let py0 = (h - ph) * 0.5;
        self.mc_panel(px0, py0, pw, ph, u);
        self.hud.text(px0 + pad, py0 + 12.0 * u, "CREATIVE INVENTORY", 1.6 * u, rgba(0.22, 0.22, 0.22, 1.0));
        if total_rows > vis_rows {
            let bw = 54.0 * u;
            let bh = 22.0 * u;
            let by = py0 + 8.0 * u;
            self.pause_mini(px0 + pw - pad - bw * 2.0 - 6.0 * u, by, bw, bh, "PREV", UiSlot::CreativeUp, u);
            self.pause_mini(px0 + pw - pad - bw, by, bw, bh, "NEXT", UiSlot::CreativeDown, u);
            self.hud.text(
                px0 + pw - pad - bw * 2.0 - 12.0 * u,
                by + 5.0 * u,
                &format!("{}-{} / {}", start_row * cols + 1, ((start_row + vis_rows) * cols).min(blocks.len()), blocks.len()),
                0.9 * u,
                rgba(0.30, 0.30, 0.34, 1.0),
            );
        }
        let start = start_row * cols;
        let end = ((start_row + vis_rows) * cols).min(blocks.len());
        for idx in start..end {
            let id = blocks[idx];
            let rel = idx - start;
            let sx = px0 + pad + (rel % cols) as f32 * step;
            let sy = py0 + 28.0 * u + (rel / cols) as f32 * step;
            self.ui_slot(sx, sy, islot, islot, u, UiSlot::CreativeBlock(id), Some(ItemStack::new(id as u16, 64)), true);
        }
        let hint = format!(
            "CLICK: 64 TO SLOT {}   -   WHEEL / PREV / NEXT: SCROLL   -   N: SURVIVAL   -   E / ESC: CLOSE",
            self.player.selected + 1
        );
        self.hud.text_centered(w * 0.5, py0 + ph + 14.0 * u, &hint, 1.15 * u, rgba(1.0, 1.0, 1.0, 0.9));
    }

    fn build_survival_ui(&mut self, w: f32, h: f32, u: f32, table: bool) {
        let dim = if table { 3usize } else { 2usize };
        let slot = 40.0 * u;
        let gap = 2.0 * u;
        let step = slot + gap;
        let grid_w = dim as f32 * step - gap;
        let grid_h = grid_w;
        let pad = 14.0 * u;
        let inv_w = 9.0 * step - gap;
        let armor_w = 3.0 * step + 6.0 * u;
        let pw = inv_w + armor_w + 2.0 * pad;
        let arrow_w = 22.0 * u;
        let out_slot = 44.0 * u;
        let gap_arrow = 10.0 * u;
        let cluster_w = grid_w + gap_arrow + arrow_w + gap_arrow + out_slot;
        let title_h = 28.0 * u;
        let preview_w = 76.0 * u;
        let preview_h = 112.0 * u;
        let armor_col_h = 4.0 * step - gap;
        let acc_y_gap = 8.0 * u;
        let rune_y_gap = 8.0 * u;
        let left_col_h = armor_col_h + acc_y_gap + 2.0 * step - gap + rune_y_gap + slot;
        let top_h = if table { (grid_h + 4.0 * u).max(preview_h) } else { preview_h }.max(left_col_h);
        let inv_y_rel = title_h + top_h + 12.0 * u;
        let inv_h = 3.0 * step - gap;
        let hot_gap = 10.0 * u;
        let ph = pad + inv_y_rel + inv_h + hot_gap + slot + pad;
        let px0 = (w - pw) * 0.5;
        let py0 = (h - ph) * 0.5;
        self.mc_panel(px0, py0, pw, ph, u);
        self.hud.text(
            px0 + pad,
            py0 + 12.0 * u,
            if table { "CRAFTING TABLE" } else { "CRAFTING" },
            1.6 * u,
            rgba(0.22, 0.22, 0.22, 1.0),
        );

        // ---- top area: armor column, character preview + 2x2, or the 3x3 grid ----
        let top_y = py0 + pad + title_h;
        let content_x = px0 + pad + armor_w;
        let content_w = pw - armor_w - 2.0 * pad;
        let cluster_x = if table {
            content_x + (content_w - cluster_w).max(0.0) * 0.5
        } else {
            let pvx = content_x;
            let pvy = top_y + (top_h - preview_h) * 0.5;
            self.mc_slot_bg(pvx, pvy, preview_w, preview_h, u, false);
            self.preview_rect = Some((pvx, pvy, preview_w, preview_h));
            let (mx, my) = self.cursor_pos;
            self.preview_hover = ((mx - (pvx + preview_w * 0.5)) / (preview_w * 0.5), (my - (pvy + preview_h * 0.5)) / (preview_h * 0.5));
            let left = pvx + preview_w + 6.0 * u;
            let right = px0 + pw - pad;
            left + ((right - left) - cluster_w).max(0.0) * 0.5
        };
        // armor slots column (helmet, chestplate, leggings, boots)
        let armor_x = px0 + pad;
        let left_y = top_y + (top_h - left_col_h) * 0.5;
        let armor_y = left_y;
        for k in 0..4 {
            let ay = armor_y + k as f32 * step;
            let st = self.player.inv.armor[k];
            self.ui_slot(armor_x, ay, slot, slot, u, UiSlot::ArmorSlot(k), st, true);
        }
        // accessory slots: 2x2 block under the armor column (top row rings, bottom amulet + belt)
        let acc_y0 = armor_y + armor_col_h + acc_y_gap;
        for k in 0..4 {
            let ax = armor_x + (k % 2) as f32 * step;
            let ay = acc_y0 + (k / 2) as f32 * step;
            let st = self.player.inv.accessories[k];
            self.ui_slot(ax, ay, slot, slot, u, UiSlot::AccessorySlot(k), st, true);
        }
        // rune slots: row of three under the accessories
        let rune_y0 = acc_y0 + 2.0 * step - gap + rune_y_gap;
        for k in 0..3 {
            let ax = armor_x + k as f32 * step;
            let st = self.player.inv.runes[k];
            self.ui_slot(ax, rune_y0, slot, slot, u, UiSlot::RuneSlot(k), st, true);
        }
        let grid_x = cluster_x;
        let grid_y = top_y + (top_h - grid_h) * 0.5;
        for gy in 0..dim {
            for gx in 0..dim {
                let i = gy * dim + gx;
                let x = grid_x + gx as f32 * step;
                let y = grid_y + gy as f32 * step;
                let st = self.craft_grid[i];
                self.ui_slot(x, y, slot, slot, u, UiSlot::CraftSlot(i), st, true);
            }
        }
        // arrow pointing to the result
        let ax = grid_x + grid_w + gap_arrow;
        let ay = grid_y + grid_h * 0.5;
        let ac = rgba(0.28, 0.28, 0.28, 1.0);
        self.hud.rect(ax, ay - 2.0 * u, arrow_w * 0.62, 4.0 * u, ac);
        self.hud.rect(ax + arrow_w * 0.58, ay - 6.0 * u, 3.0 * u, 12.0 * u, ac);
        self.hud.rect(ax + arrow_w * 0.58 + 3.0 * u, ay - 4.0 * u, 3.0 * u, 8.0 * u, ac);
        self.hud.rect(ax + arrow_w * 0.58 + 6.0 * u, ay - 2.0 * u, 3.0 * u, 4.0 * u, ac);

        // result slot
        let idx_match = items::match_recipe(&self.craft_grid, dim);
        self.craft_result = idx_match;
        let out_x = ax + arrow_w + gap_arrow;
        let out_y = grid_y + (grid_h - out_slot) * 0.5;
        let result = idx_match.map(|i| items::recipes()[i].result);
        self.ui_slot(out_x, out_y, out_slot, out_slot, u, UiSlot::CraftOutput, result, true);

        // ---- player inventory: 3 x 9 + hotbar ----
        let inv_y = py0 + pad + inv_y_rel;
        let ix0 = px0 + pad;
        for r in 0..3 {
            for c in 0..9 {
                let i = 9 + r * 9 + c;
                let x = ix0 + c as f32 * step;
                let y = inv_y + r as f32 * step;
                let st = self.player.inv.slots[i];
                self.ui_slot(x, y, slot, slot, u, UiSlot::InvSlot(i), st, true);
            }
        }
        let hy = inv_y + inv_h + hot_gap;
        for c in 0..9 {
            let x = ix0 + c as f32 * step;
            let st = self.player.inv.slots[c];
            self.ui_slot(x, hy, slot, slot, u, UiSlot::InvSlot(c), st, true);
        }
        let hint = "LMB: TAKE / PLACE   -   LMB DRAG: SPLIT   -   RMB DRAG: 1 EACH   -   SHIFT+LMB: QUICK MOVE   -   E / ESC: CLOSE";
        self.hud.text_centered(w * 0.5, py0 + ph + 14.0 * u, hint, 1.15 * u, rgba(1.0, 1.0, 1.0, 0.9));
    }

    fn build_furnace_ui(&mut self, w: f32, h: f32, u: f32, pos: (i32, i32, i32)) {
        let f = self.world.furnaces.get(&pos).copied().unwrap_or_default();
        let slot = 40.0 * u;
        let fslot = 44.0 * u;
        let gap = 2.0 * u;
        let step = slot + gap;
        let pad = 14.0 * u;
        let inv_w = 9.0 * step - gap;
        let pw = inv_w + 2.0 * pad;
        let title_h = 28.0 * u;
        let top_h = 136.0 * u;
        let inv_y_rel = title_h + top_h + 6.0 * u;
        let inv_h = 3.0 * step - gap;
        let hot_gap = 10.0 * u;
        let ph = pad + inv_y_rel + inv_h + hot_gap + slot + pad;
        let px0 = (w - pw) * 0.5;
        let py0 = (h - ph) * 0.5;
        self.mc_panel(px0, py0, pw, ph, u);
        self.hud.text(px0 + pad, py0 + 12.0 * u, "FURNACE", 1.6 * u, rgba(0.22, 0.22, 0.22, 1.0));
        let top_y = py0 + pad + title_h;
        let in_x = px0 + 88.0 * u;
        let in_y = top_y + 2.0 * u;
        let fu_x = in_x;
        let fu_y = in_y + fslot + 20.0 * u;
        let out_x = px0 + pw - 88.0 * u - fslot;
        let out_y = in_y + 12.0 * u;
        self.ui_slot(in_x, in_y, fslot, fslot, u, UiSlot::FurnaceSlot(0), f.input, true);
        self.ui_slot(fu_x, fu_y, fslot, fslot, u, UiSlot::FurnaceSlot(1), f.fuel, true);
        self.ui_slot(out_x, out_y, fslot, fslot, u, UiSlot::FurnaceSlot(2), f.output, true);
        let label = rgba(0.20, 0.20, 0.20, 1.0);
        self.hud.text_centered(in_x + fslot * 0.5, in_y + fslot + 3.0 * u, "INPUT", 0.85 * u, label);
        self.hud.text_centered(fu_x + fslot * 0.5, fu_y + fslot + 3.0 * u, "FUEL", 0.85 * u, label);
        self.hud.text_centered(out_x + fslot * 0.5, out_y + fslot + 3.0 * u, "OUTPUT", 0.85 * u, label);
        // flame: vertical bar between input and fuel
        let bx = in_x + fslot + 14.0 * u;
        let by = in_y + 4.0 * u;
        let bw = 10.0 * u;
        let bh = fu_y + fslot - 16.0 * u - by;
        self.hud.rect(bx, by, bw, bh, rgba(0.24, 0.24, 0.24, 0.95));
        let burn = if f.burn_total > 0.0 { (f.burn_time / f.burn_total).clamp(0.0, 1.0) } else { 0.0 };
        if burn > 0.0 {
            let hgt = bh * burn;
            self.hud.rect(bx + 1.0 * u, by + bh - hgt, bw - 2.0 * u, hgt, rgba(1.0, 0.55, 0.15, 0.98));
            self.hud.rect(bx + 3.0 * u, by + bh - hgt, bw * 0.3, hgt, rgba(1.0, 0.86, 0.42, 0.85));
        }
        // progress arrow between input and output
        let pbx = in_x + fslot + 36.0 * u;
        let pby = in_y + fslot * 0.5 - 8.0 * u;
        let pbw = (out_x - 14.0 * u - pbx).max(50.0 * u);
        let pbh = 16.0 * u;
        self.hud.rect(pbx, pby, pbw, pbh, rgba(0.24, 0.24, 0.24, 0.95));
        let prog = (f.cook_progress / items::SMELT_TIME).clamp(0.0, 1.0);
        if prog > 0.0 {
            self.hud.rect(pbx + 2.0 * u, pby + 2.0 * u, (pbw - 4.0 * u) * prog, pbh - 4.0 * u, rgba(0.93, 0.93, 0.93, 0.95));
        }
        let status = format!("{}%", (prog * 100.0).round() as i32);
        self.hud.text_centered(pbx + pbw * 0.5, pby + pbh + 4.0 * u, &status, 0.9 * u, label);
        // player inventory + hotbar (so fuel and ore can be moved while the furnace is open)
        let inv_y = py0 + pad + inv_y_rel;
        let ix0 = px0 + pad;
        for r in 0..3 {
            for c in 0..9 {
                let i = 9 + r * 9 + c;
                let x = ix0 + c as f32 * step;
                let y = inv_y + r as f32 * step;
                let st = self.player.inv.slots[i];
                self.ui_slot(x, y, slot, slot, u, UiSlot::InvSlot(i), st, true);
            }
        }
        let hy = inv_y + inv_h + hot_gap;
        for c in 0..9 {
            let x = ix0 + c as f32 * step;
            let st = self.player.inv.slots[c];
            self.ui_slot(x, hy, slot, slot, u, UiSlot::InvSlot(c), st, true);
        }
        let hint = "LMB: TAKE / PLACE   -   LMB DRAG: SPLIT   -   RMB DRAG: 1 EACH   -   SHIFT+LMB: QUICK MOVE   -   E / ESC: CLOSE";
        self.hud.text_centered(w * 0.5, py0 + ph + 14.0 * u, hint, 1.15 * u, rgba(1.0, 1.0, 1.0, 0.9));
    }

    fn build_backpack_ui(&mut self, w: f32, h: f32, u: f32) {
        let slot = 40.0 * u;
        let gap = 2.0 * u;
        let step = slot + gap;
        let pad = 14.0 * u;
        let inv_w = 9.0 * step - gap;
        let pw = inv_w + 2.0 * pad;
        let title_h = 26.0 * u;
        let bp_h = slot;
        let inv_y_rel = title_h + bp_h + 14.0 * u;
        let inv_h = 3.0 * step - gap;
        let hot_gap = 10.0 * u;
        let ph = pad + inv_y_rel + inv_h + hot_gap + slot + pad;
        let px0 = (w - pw) * 0.5;
        let py0 = (h - ph) * 0.5;
        self.mc_panel(px0, py0, pw, ph, u);
        self.hud.text(px0 + pad, py0 + 11.0 * u, "BACKPACK", 1.6 * u, rgba(0.22, 0.22, 0.22, 1.0));
        let ix0 = px0 + pad;
        let by0 = py0 + pad + title_h;
        for c in 0..9 {
            let x = ix0 + c as f32 * step;
            let st = self.player.backpack[c];
            self.ui_slot(x, by0, slot, slot, u, UiSlot::BackpackSlot(c as u8), st, true);
        }
        let inv_y = py0 + pad + inv_y_rel;
        for r in 0..3 {
            for c in 0..9 {
                let i = 9 + r * 9 + c;
                let x = ix0 + c as f32 * step;
                let y = inv_y + r as f32 * step;
                let st = self.player.inv.slots[i];
                self.ui_slot(x, y, slot, slot, u, UiSlot::InvSlot(i), st, true);
            }
        }
        let hy = inv_y + inv_h + hot_gap;
        for c in 0..9 {
            let x = ix0 + c as f32 * step;
            let st = self.player.inv.slots[c];
            self.ui_slot(x, hy, slot, slot, u, UiSlot::InvSlot(c), st, true);
        }
        let hint = "LMB: TAKE / PLACE   -   LMB DRAG: SPLIT   -   RMB DRAG: 1 EACH   -   SHIFT+LMB: QUICK MOVE   -   R: SORT   -   E / ESC: CLOSE";
        self.hud.text_centered(w * 0.5, py0 + ph + 14.0 * u, hint, 1.15 * u, rgba(1.0, 1.0, 1.0, 0.9));
    }

    fn build_chest_ui(&mut self, w: f32, h: f32, u: f32, pos: (i32, i32, i32)) {
        let chest = self.world.chests.get(&pos).copied().unwrap_or_default();
        let slot = 40.0 * u;
        let gap = 2.0 * u;
        let step = slot + gap;
        let pad = 14.0 * u;
        let inv_w = 9.0 * step - gap;
        let pw = inv_w + 2.0 * pad;
        let title_h = 26.0 * u;
        let chest_h = 3.0 * step - gap;
        let inv_y_rel = title_h + chest_h + 16.0 * u;
        let inv_h = 3.0 * step - gap;
        let hot_gap = 10.0 * u;
        let ph = pad + inv_y_rel + inv_h + hot_gap + slot + pad;
        let px0 = (w - pw) * 0.5;
        let py0 = (h - ph) * 0.5;
        self.mc_panel(px0, py0, pw, ph, u);
        self.hud.text(px0 + pad, py0 + 11.0 * u, "CHEST", 1.6 * u, rgba(0.22, 0.22, 0.22, 1.0));
        let ix0 = px0 + pad;
        // the chest's 3 x 9 grid
        let cy0 = py0 + pad + title_h;
        for r in 0..3 {
            for c in 0..9 {
                let k = r * 9 + c;
                let x = ix0 + c as f32 * step;
                let y = cy0 + r as f32 * step;
                self.ui_slot(x, y, slot, slot, u, UiSlot::ChestSlot(k as u8), chest.slots[k], true);
            }
        }
        // player inventory + hotbar so loot can be moved straight into the backpack
        let inv_y = py0 + pad + inv_y_rel;
        for r in 0..3 {
            for c in 0..9 {
                let i = 9 + r * 9 + c;
                let x = ix0 + c as f32 * step;
                let y = inv_y + r as f32 * step;
                let st = self.player.inv.slots[i];
                self.ui_slot(x, y, slot, slot, u, UiSlot::InvSlot(i), st, true);
            }
        }
        let hy = inv_y + inv_h + hot_gap;
        for c in 0..9 {
            let x = ix0 + c as f32 * step;
            let st = self.player.inv.slots[c];
            self.ui_slot(x, hy, slot, slot, u, UiSlot::InvSlot(c), st, true);
        }
        let hint = "LMB: TAKE / PLACE   -   LMB DRAG: SPLIT   -   RMB DRAG: 1 EACH   -   SHIFT+LMB: QUICK MOVE   -   E / ESC: CLOSE";
        self.hud.text_centered(w * 0.5, py0 + ph + 14.0 * u, hint, 1.15 * u, rgba(1.0, 1.0, 1.0, 0.9));
    }

    /// Reset transient render state when swapping dimensions (keeps player, settings, audio).
    fn reset_dimension_render_state(&mut self) {
        self.world_id += 1;
        self.gpu_chunks.clear();
        self.gen_inflight.clear();
        self.mesh_inflight.clear();
        self.particles.clear();
        self.item_entities.clear();
        self.minecarts.clear();
        self.riding_cart = None;
        self.fishing = None;
        self.boats.clear();
        self.riding_boat = None;
        self.riding_horse = None;
        self.spell_projectiles.clear();
        self.spell_cooldown = 0.0;
        self.thrown.clear();
        self.grapple_line = None;
        self.grapple_cd = 0.0;
        self.parachute_timer = 0.0;
        self.caravan = None;
        self.caravan_offers.clear();
        self.meteors.clear();
        self.meteor_shower_left = 0;
        self.creative_scroll = 0;
        self.anvil_item = None;
        self.chunk_scan_timer = 0.0;
        self.last_chunk = None;
        self.plate_timer = 0.0;
        self.sandstorm_left = 0.0;
        self.festival_left = 0.0;
        self.arrows.clear();
        self.mobs.clear();
        self.villagers.clear();
        self.villager_villages.clear();
        self.breaking = None;
        self.break_progress = 0.0;
        self.inventory_open = false;
        self.inv_ui = InvUi::None;
        self.drag = None;
        self.held_stack = None;
        self.preview_rect = None;
        self.foot_accum = 0.0;
        self.swim_accum = 0.0;
        self.player_burn = 0.0;
        self.player_burn_tick = 0.0;
        self.player_lava_hit = 0.0;
        self.in_achievements = false;
        self.in_skills = false;
        self.portal_timer = 0.0;
    }

    /// Teleport through a portal: Nether scales 1:8, the End is a fixed central island.
    fn teleport_dimension(&mut self) {
        let feet_block = self.world.get_block(
            self.player.pos.x.floor() as i32,
            self.player.pos.y.floor() as i32,
            self.player.pos.z.floor() as i32,
        );
        if self.world.dimension == Dimension::Aether {
            // leave the Aether back to the overworld spawn area
            let target_dim = Dimension::Overworld;
            let tx = self.player.spawn.x.round() as i32;
            let tz = self.player.spawn.z.round() as i32;
            let mut target = match self.other_world.take() {
                Some(w) if w.dimension == target_dim => w,
                Some(w) => {
                    self.other_world = Some(w);
                    World::new_with_dimension(self.world.seed, target_dim)
                }
                None => World::new_with_dimension(self.world.seed, target_dim),
            };
            target.ensure_chunk(tx >> 4, tz >> 4);
            let h = target.column_info(tx, tz).height;
            let arrival = Vec3::new(tx as f32 + 0.5, h as f32 + 1.05, tz as f32 + 0.5);
            let old = std::mem::replace(&mut self.world, target);
            self.other_world = Some(old);
            self.player.pos = arrival;
            self.player.vel = Vec3::ZERO;
            self.player.fall_distance = 0.0;
            self.reset_dimension_render_state();
            self.portal_cooldown = 3.0;
            self.fade = 1.0;
            self.audio.play(Sfx::UiOpen, None);
            log::info!("returned from Aether to {:?}", arrival);
            return;
        }
        if feet_block == AETHER_PORTAL && self.world.dimension == Dimension::Overworld {
            let mut target = match self.other_world.take() {
                Some(w) if w.dimension == Dimension::Aether => w,
                Some(w) => {
                    self.other_world = Some(w);
                    World::new_with_dimension(self.world.seed, Dimension::Aether)
                }
                None => World::new_with_dimension(self.world.seed, Dimension::Aether),
            };
            let arrival = target.aether_arrival();
            let old = std::mem::replace(&mut self.world, target);
            self.other_world = Some(old);
            self.player.pos = arrival;
            self.player.vel = Vec3::ZERO;
            self.player.fall_distance = 0.0;
            self.reset_dimension_render_state();
            self.portal_cooldown = 3.5;
            self.fade = 1.0;
            self.audio.play(Sfx::UiOpen, None);
            self.ach("aether");
            log::info!("teleported to Aether at {:?}", arrival);
            return;
        }
        if self.world.dimension == Dimension::End {
            // leave the End back to the overworld spawn area
            let target_dim = Dimension::Overworld;
            let tx = self.player.spawn.x.round() as i32;
            let tz = self.player.spawn.z.round() as i32;
            let mut target = match self.other_world.take() {
                Some(w) if w.dimension == target_dim => w,
                Some(w) => { self.other_world = Some(w); World::new_with_dimension(self.world.seed, target_dim) }
                None => World::new_with_dimension(self.world.seed, target_dim),
            };
            let arrival = target.find_or_create_portal(tx, tz);
            let old = std::mem::replace(&mut self.world, target);
            self.other_world = Some(old);
            self.player.pos = arrival;
            self.player.vel = Vec3::ZERO;
            self.player.fall_distance = 0.0;
            self.reset_dimension_render_state();
            self.portal_cooldown = 3.0;
            self.fade = 1.0;
            self.audio.play(Sfx::UiOpen, None);
            self.ach("nether");
            return;
        }
        if feet_block == END_PORTAL && self.world.dimension == Dimension::Overworld {
            let mut target = match self.other_world.take() {
                Some(w) if w.dimension == Dimension::End => w,
                Some(w) => { self.other_world = Some(w); World::new_with_dimension(self.world.seed, Dimension::End) }
                None => World::new_with_dimension(self.world.seed, Dimension::End),
            };
            let arrival = target.end_arrival();
            let old = std::mem::replace(&mut self.world, target);
            self.other_world = Some(old);
            self.player.pos = arrival;
            self.player.vel = Vec3::ZERO;
            self.player.fall_distance = 0.0;
            self.reset_dimension_render_state();
            if !self.world.end_dragon_defeated && !self.mobs.iter().any(|m| m.kind == mobs::MobKind::EnderDragon) {
                let mut d = mobs::Mob::new(mobs::MobKind::EnderDragon, Vec3::new(0.0, 104.0, 0.0));
                d.yaw = 0.0;
                self.mobs.push(d);
            }
            for _ in 0..6 {
                mobs::try_spawn_end(&self.world, &mut self.mobs, self.player.pos, &mut self.mob_rng);
            }
            self.portal_cooldown = 3.5;
            self.fade = 1.0;
            self.audio.play(Sfx::UiOpen, None);
            self.ach("the_end");
            log::info!("teleported to End at {:?}", arrival);
            return;
        }
        let target_dim = if self.world.dimension == Dimension::Nether { Dimension::Overworld } else { Dimension::Nether };
        let scale = if target_dim == Dimension::Nether { 1.0 / 8.0 } else { 8.0 };
        let tx = (self.player.pos.x * scale).round() as i32;
        let tz = (self.player.pos.z * scale).round() as i32;
        let mut target = match self.other_world.take() {
            Some(w) if w.dimension == target_dim => w,
            Some(w) => {
                self.other_world = Some(w);
                World::new_with_dimension(self.world.seed, target_dim)
            }
            None => World::new_with_dimension(self.world.seed, target_dim),
        };
        let arrival = target.find_or_create_portal(tx, tz);
        let old = std::mem::replace(&mut self.world, target);
        self.other_world = Some(old);
        self.player.pos = arrival;
        self.player.vel = Vec3::ZERO;
        self.player.fall_distance = 0.0;
        self.reset_dimension_render_state();
        self.portal_cooldown = 3.0;
        self.fade = 1.0;
        self.audio.play(Sfx::UiOpen, None);
        if self.world.dimension == Dimension::Nether { self.ach("nether"); }
        log::info!("teleported to {:?} at {:?}", self.world.dimension, arrival);
    }

    /// Death in the Nether brings the player back to the overworld spawn.
    fn return_to_overworld_spawn(&mut self) {
        if !matches!(self.world.dimension, Dimension::Nether | Dimension::Aether) {
            return;
        }
        let got = match self.other_world.take() {
            Some(w) if w.dimension == Dimension::Overworld => {
                let dead = std::mem::replace(&mut self.world, w);
                self.other_world = Some(dead);
                true
            }
            Some(w) => {
                self.other_world = Some(w);
                false
            }
            None => false,
        };
        if !got {
            let ow = World::new_with_dimension(self.world.seed, Dimension::Overworld);
            let dead = std::mem::replace(&mut self.world, ow);
            self.other_world = Some(dead);
        }
        self.reset_dimension_render_state();
        self.player.pos = self.player.spawn;
        self.player.vel = Vec3::ZERO;
        self.portal_cooldown = 2.0;
        self.fade = 1.0;
    }

    fn click_accessory_slot(&mut self, k: usize, _right: bool) {
        if k >= 4 {
            return;
        }
        let slot = self.player.inv.accessories[k];
        match (self.held_stack, slot) {
            (None, Some(s)) => {
                self.held_stack = Some(s);
                self.player.inv.accessories[k] = None;
            }
            (None, None) => {}
            (Some(h), None) => {
                if items::accessory_fits(k, h.id) {
                    self.player.inv.accessories[k] = Some(ItemStack { id: h.id, count: 1, dur: h.dur, ench: h.ench });
                    let rest = h.count.saturating_sub(1);
                    self.held_stack = if rest == 0 { None } else { Some(ItemStack { count: rest, ..h }) };
                    self.ach("accessory");
                    self.audio.play(Sfx::UiClick, None);
                }
            }
            (Some(h), Some(s)) => {
                if items::accessory_fits(k, h.id) {
                    self.player.inv.accessories[k] = Some(ItemStack { id: h.id, count: 1, dur: h.dur, ench: h.ench });
                    self.held_stack = Some(s);
                    self.ach("accessory");
                    self.audio.play(Sfx::UiClick, None);
                }
            }
        }
    }

    fn click_rune_slot(&mut self, k: usize, _right: bool) {
        if k >= 3 {
            return;
        }
        let slot = self.player.inv.runes[k];
        match (self.held_stack, slot) {
            (None, Some(s)) => {
                self.held_stack = Some(s);
                self.player.inv.runes[k] = None;
            }
            (None, None) => {}
            (Some(h), None) => {
                if items::is_rune(h.id) {
                    self.player.inv.runes[k] = Some(ItemStack { id: h.id, count: 1, dur: h.dur, ench: h.ench });
                    let rest = h.count.saturating_sub(1);
                    self.held_stack = if rest == 0 { None } else { Some(ItemStack { count: rest, ..h }) };
                    self.ach("runesmith");
                    self.audio.play(Sfx::UiClick, None);
                }
            }
            (Some(h), Some(s)) => {
                if items::is_rune(h.id) {
                    self.player.inv.runes[k] = Some(ItemStack { id: h.id, count: 1, dur: h.dur, ench: h.ench });
                    self.held_stack = Some(s);
                    self.ach("runesmith");
                    self.audio.play(Sfx::UiClick, None);
                }
            }
        }
    }

    fn click_armor_slot(&mut self, k: usize, _right: bool) {
        if k >= 4 {
            return;
        }
        let slot = self.player.inv.armor[k];
        let fits = |id: u16| items::armor_info(id).map_or(false, |(kind, _)| kind as usize == k);
        match (self.held_stack, slot) {
            (None, Some(s)) => {
                self.held_stack = Some(s);
                self.player.inv.armor[k] = None;
            }
            (None, None) => {}
            (Some(h), None) => {
                if fits(h.id) {
                    self.player.inv.armor[k] = Some(ItemStack { id: h.id, count: 1, dur: h.dur, ench: h.ench });
                    let rest = h.count.saturating_sub(1);
                    self.held_stack = if rest == 0 { None } else { Some(ItemStack { count: rest, ..h }) };
                }
            }
            (Some(h), Some(s)) => {
                if fits(h.id) {
                    self.player.inv.armor[k] = Some(ItemStack { id: h.id, count: 1, dur: h.dur, ench: h.ench });
                    self.held_stack = Some(s);
                }
            }
        }
    }

    /// Explosion consequences for a TNT block: sound, dust, damage and knockback to nearby
    /// entities (block destruction and chain-arming already happened inside World::tick_tnt).
    fn apply_tnt_blast(&mut self, pos: (i32, i32, i32)) {
        let c = Vec3::new(pos.0 as f32 + 0.5, pos.1 as f32 + 0.5, pos.2 as f32 + 0.5);
        self.audio.play(Sfx::Explosion, Some(c));
        self.spawn_particles_at(c, atlas::t::STONE, 26);
        let pp = self.player.pos + Vec3::new(0.0, 0.9, 0.0);
        let dp = pp.distance(c);
        if dp < 8.0 {
            let k = 1.0 - dp / 8.0;
            self.player.damage(k * 20.0);
            let away = Vec3::new(pp.x - c.x, 0.0, pp.z - c.z).normalize_or_zero();
            self.player.vel += away * (12.0 * k) + Vec3::new(0.0, 7.0 * k, 0.0);
        }
        for m in self.mobs.iter_mut() {
            if m.health <= 0.0 {
                continue;
            }
            let mp = m.pos + Vec3::new(0.0, 0.7, 0.0);
            let dm = mp.distance(c);
            if dm < 8.0 {
                let k = 1.0 - dm / 8.0;
                m.health -= k * 25.0;
                m.hurt_timer = 0.35;
                let away = Vec3::new(mp.x - c.x, 0.0, mp.z - c.z).normalize_or_zero();
                m.vel += away * (10.0 * k) + Vec3::new(0.0, 5.0 * k, 0.0);
            }
        }
        for v in self.villagers.iter_mut() {
            if v.health <= 0.0 {
                continue;
            }
            let vp = v.pos + Vec3::new(0.0, 0.9, 0.0);
            let dv = vp.distance(c);
            if dv < 8.0 {
                let k = 1.0 - dv / 8.0;
                v.health -= k * 25.0;
                v.hurt_timer = 0.35;
                let away = Vec3::new(vp.x - c.x, 0.0, vp.z - c.z).normalize_or_zero();
                v.vel += away * (10.0 * k) + Vec3::new(0.0, 5.0 * k, 0.0);
            }
        }
    }

    fn accept_quest_offer(&mut self, idx: u8) {
        if self.world.active_quest.is_some() {
            return;
        }
        let day = (self.world.time / DAY_LENGTH) as i64;
        let offers = crate::quests::offers(self.world.seed, day, self.open_quest_pos, self.world.quests_completed);
        let Some(q) = offers.get(idx as usize) else { return };
        self.world.active_quest = Some(crate::quests::ActiveQuest {
            kind: q.kind,
            target: q.target,
            need: q.need,
            progress: 0,
            reward_item: q.reward_item,
            reward_count: q.reward_count,
        });
        self.toast = Some(("CONTRACT ACCEPTED".into(), 1.8));
        self.audio.play(Sfx::UiClick, None);
    }

    fn claim_quest(&mut self) {
        let Some(q) = self.world.active_quest.clone() else { return };
        if !q.ready(&self.player.inv) {
            self.toast = Some(("CONTRACT NOT COMPLETE".into(), 1.5));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        if q.kind == crate::quests::QuestKind::Collect {
            self.player.inv.remove_item(q.target, q.need);
        }
        let reward = ItemStack::new(q.reward_item, q.reward_count);
        self.give_or_drop(reward);
        self.world.active_quest = None;
        self.world.quests_completed = self.world.quests_completed.saturating_add(1);
        self.add_xp(20.0);
        self.ach("quest");
        self.audio.play(Sfx::Craft, None);
        let label = format!("CONTRACT COMPLETE: +{} {}", q.reward_count, items::item_props(q.reward_item).name);
        self.toast = Some((label, 2.8));
    }

    fn abandon_quest(&mut self) {
        if self.world.active_quest.take().is_some() {
            self.toast = Some(("CONTRACT ABANDONED".into(), 1.6));
            self.audio.play(Sfx::UiClick, None);
        }
    }

    fn build_quests_ui(&mut self, w: f32, h: f32, u: f32) {
        let pad = 16.0 * u;
        let pw = 620.0 * u;
        let row_h = 76.0 * u;
        let row_gap = 8.0 * u;
        let active = self.world.active_quest.clone();
        let active_h = row_h + 20.0 * u + 10.0 * u + 30.0 * u;
        let body_h = if active.is_some() { active_h } else { 3.0 * row_h + 2.0 * row_gap + 22.0 * u };
        let ph = pad + 34.0 * u + body_h + pad;
        let px0 = (w - pw) * 0.5;
        let py0 = (h - ph) * 0.5;
        self.mc_panel(px0, py0, pw, ph, u);
        self.hud.text(px0 + pad, py0 + 10.0 * u, "QUEST BOARD", 1.7 * u, rgba(0.22, 0.22, 0.22, 1.0));
        let done_txt = format!("COMPLETED: {}", self.world.quests_completed);
        let dw = Hud::text_width(&done_txt, 1.0 * u) - 1.0 * u;
        self.hud.text(px0 + pw - pad - dw, py0 + 14.0 * u, &done_txt, 1.0 * u, rgba(0.30, 0.30, 0.34, 0.95));
        let mut y = py0 + pad + 34.0 * u;
        let rw = pw - pad * 2.0;
        if let Some(q) = active {
            let prog = q.progress_for(&self.player.inv);
            let ready = prog >= q.need;
            self.hud.rect(px0 + pad, y, rw, row_h + 20.0 * u, rgba(0.0, 0.0, 0.0, 0.16));
            self.hud.frame(px0 + pad, y, rw, row_h + 20.0 * u, 1.0 * u, rgba(0.0, 0.0, 0.0, 0.3));
            self.hud.text(px0 + pad + 10.0 * u, y + 8.0 * u, &q.title(), 1.3 * u, rgba(0.10, 0.10, 0.12, 1.0));
            self.hud.text(px0 + pad + 10.0 * u, y + 29.0 * u, &q.desc(), 1.0 * u, rgba(0.22, 0.22, 0.26, 0.95));
            self.hud.text(
                px0 + pad + 10.0 * u,
                y + 48.0 * u,
                &format!("PROGRESS {}/{}   REWARD: {}", prog, q.need, q.reward_label()),
                1.0 * u,
                if ready { rgba(0.14, 0.42, 0.12, 0.95) } else { rgba(0.48, 0.30, 0.10, 0.95) },
            );
            y += row_h + 20.0 * u + 10.0 * u;
            let bw = (rw - 12.0 * u) * 0.5;
            let bh = 30.0 * u;
            self.pause_mini(px0 + pad, y, bw, bh, if ready { "CLAIM REWARD" } else { "NOT READY" }, UiSlot::QuestClaim, u);
            self.pause_mini(px0 + pad + bw + 12.0 * u, y, bw, bh, "ABANDON", UiSlot::QuestAbandon, u);
        } else {
            let day = (self.world.time / DAY_LENGTH) as i64;
            let offers = crate::quests::offers(self.world.seed, day, self.open_quest_pos, self.world.quests_completed);
            let (mx, my) = self.cursor_pos;
            for (i, q) in offers.iter().enumerate() {
                let hovered = mx >= px0 + pad && mx <= px0 + pad + rw && my >= y && my <= y + row_h;
                self.hud.rect(px0 + pad, y, rw, row_h, if hovered { rgba(0.30, 0.50, 0.24, 0.30) } else { rgba(0.0, 0.0, 0.0, 0.16) });
                self.hud.frame(
                    px0 + pad,
                    y,
                    rw,
                    row_h,
                    1.0 * u,
                    if hovered { rgba(0.2, 0.4, 0.15, 0.9) } else { rgba(0.0, 0.0, 0.0, 0.35) },
                );
                self.hud.text(px0 + pad + 10.0 * u, y + 8.0 * u, &q.title(), 1.3 * u, rgba(0.10, 0.10, 0.12, 1.0));
                self.hud.text(px0 + pad + 10.0 * u, y + 29.0 * u, &q.desc(), 1.0 * u, rgba(0.22, 0.22, 0.26, 0.95));
                self.hud.text(px0 + pad + 10.0 * u, y + 48.0 * u, &format!("REWARD: {}", q.reward_label()), 1.0 * u, rgba(0.14, 0.42, 0.12, 0.95));
                self.ui_slots.push((px0 + pad, y, rw, row_h, UiSlot::QuestOffer(i as u8)));
                y += row_h + row_gap;
            }
            self.hud.text_centered(w * 0.5, y + 4.0 * u, "CLICK A CONTRACT TO ACCEPT IT", 1.05 * u, rgba(0.30, 0.30, 0.34, 0.9));
        }
        self.hud.text_centered(w * 0.5, py0 + ph + 14.0 * u, "E / ESC: CLOSE", 1.1 * u, rgba(1.0, 1.0, 1.0, 0.9));
    }

    fn apply_anvil_enchant(&mut self, kind: u8) {
        let Some(mut st) = self.anvil_item else { return };
        if kind as usize >= items::ENCHANT_COUNT || !items::enchant_valid(st.id, kind) {
            self.toast = Some(("CANNOT ENCHANT THIS".into(), 1.4));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        let cur = items::ench_level(&st, kind);
        if cur >= items::ENCHANT_MAX {
            self.toast = Some(("MAX LEVEL".into(), 1.2));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        let next = cur + 1;
        let cost = items::enchant_cost(next);
        if self.player.inv.count(items::ITEM_AMETHYST_SHARD) < cost {
            self.toast = Some((format!("NEED {} AMETHYST SHARDS", cost), 1.5));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        if self.player.mode != GameMode::Creative {
            self.player.inv.remove_item(items::ITEM_AMETHYST_SHARD, cost);
        }
        items::set_ench_level(&mut st, kind, next);
        self.anvil_item = Some(st);
        self.ach("enchant");
        self.audio.play(Sfx::Craft, None);
        self.toast = Some((format!("{} {}", items::ENCHANT_NAMES[kind as usize], items::roman(next)), 1.6));
    }

    fn apply_anvil_reforge(&mut self) {
        let Some(mut st) = self.anvil_item else {
            return;
        };
        let valid: Vec<u8> = (0..items::ENCHANT_COUNT as u8).filter(|&k| items::enchant_valid(st.id, k)).collect();
        if valid.is_empty() {
            self.toast = Some(("CANNOT REFORGE THIS".into(), 1.4));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        let cost = 6u32;
        if self.player.mode != GameMode::Creative && self.player.inv.count(items::ITEM_AMETHYST_SHARD) < cost {
            self.toast = Some((format!("NEED {} AMETHYST SHARDS", cost), 1.5));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        if self.player.mode != GameMode::Creative {
            self.player.inv.remove_item(items::ITEM_AMETHYST_SHARD, cost);
        }
        let cur_total: u32 = (0..items::ENCHANT_COUNT as u8).map(|k| items::ench_level(&st, k) as u32).sum();
        let max_total = valid.len() as u32 * items::ENCHANT_MAX as u32;
        let mut total = (cur_total + 1).min(max_total);
        st.ench = 0;
        let mut guard = 0;
        while total > 0 && guard < 400 {
            guard += 1;
            let k = valid[(self.mob_rng.f32() * valid.len() as f32) as usize % valid.len()];
            if items::ench_level(&st, k) < items::ENCHANT_MAX {
                let lvl = items::ench_level(&st, k) + 1;
                items::set_ench_level(&mut st, k, lvl);
                total -= 1;
            }
        }
        self.anvil_item = Some(st);
        self.ach("runesmith");
        self.audio.play(Sfx::Craft, None);
        self.toast = Some((format!("REFORGED: {}", items::enchant_summary(st.ench)), 2.2));
    }

    fn build_anvil_ui(&mut self, w: f32, h: f32, u: f32) {
        let pad = 16.0 * u;
        let pw = 520.0 * u;
        let row_h = 34.0 * u;
        let row_gap = 4.0 * u;
        let title_h = 30.0 * u;
        let item_h = 62.0 * u;
        let ph = pad + title_h + item_h + items::ENCHANT_COUNT as f32 * (row_h + row_gap) + row_h + 12.0 * u + 28.0 * u + pad;
        let px0 = (w - pw) * 0.5;
        let py0 = (h - ph) * 0.5;
        self.mc_panel(px0, py0, pw, ph, u);
        self.hud.text(px0 + pad, py0 + 10.0 * u, "ANVIL", 1.6 * u, rgba(0.22, 0.22, 0.22, 1.0));
        let shards = self.player.inv.count(items::ITEM_AMETHYST_SHARD);
        let stxt = format!("AMETHYST SHARDS: {}", shards);
        let sw = Hud::text_width(&stxt, 1.0 * u) - 1.0 * u;
        self.hud.text(px0 + pw - pad - sw, py0 + 14.0 * u, &stxt, 1.0 * u, rgba(0.30, 0.20, 0.44, 0.95));
        let slot = 44.0 * u;
        let sy = py0 + pad + title_h;
        self.ui_slot(px0 + pad, sy, slot, slot, u, UiSlot::AnvilSlot, self.anvil_item, true);
        let some = self.anvil_item;
        if let Some(st) = some {
            let label = self.stack_label(st);
            self.hud.text(px0 + pad + slot + 12.0 * u, sy + 2.0 * u, &label, 1.05 * u, rgba(0.12, 0.12, 0.14, 0.95));
            let ench = items::enchant_summary(st.ench);
            if !ench.is_empty() {
                self.hud.text(px0 + pad + slot + 12.0 * u, sy + 22.0 * u, &ench, 0.95 * u, rgba(0.34, 0.18, 0.48, 0.95));
            }
        } else {
            self.hud.text(px0 + pad + slot + 12.0 * u, sy + 14.0 * u, "PLACE A WEAPON, TOOL OR ARMOR", 1.0 * u, rgba(0.30, 0.30, 0.34, 0.85));
        }
        let mut y = sy + slot + 10.0 * u;
        let rw = pw - pad * 2.0;
        let (mx, my) = self.cursor_pos;
        for k in 0..items::ENCHANT_COUNT {
            let kind = k as u8;
            let valid = some.map_or(false, |st| items::enchant_valid(st.id, kind));
            let lvl = some.map_or(0, |st| items::ench_level(&st, kind));
            let maxed = lvl >= items::ENCHANT_MAX;
            let next = lvl + 1;
            let cost = items::enchant_cost(next);
            let can = valid && !maxed && shards >= cost;
            let x = px0 + pad;
            let hovered = mx >= x && mx <= x + rw && my >= y && my <= y + row_h;
            let fill = if hovered && can {
                rgba(0.30, 0.50, 0.24, 0.32)
            } else if valid && !maxed {
                rgba(0.0, 0.0, 0.0, 0.16)
            } else {
                rgba(0.25, 0.25, 0.25, 0.14)
            };
            self.hud.rect(x, y, rw, row_h, fill);
            self.hud.frame(x, y, rw, row_h, 1.0 * u, if hovered && can { rgba(0.2, 0.4, 0.15, 0.9) } else { rgba(0.0, 0.0, 0.0, 0.3) });
            let name_col = if valid { rgba(0.12, 0.12, 0.16, 1.0) } else { rgba(0.42, 0.42, 0.46, 0.8) };
            self.hud.text(x + 10.0 * u, y + 7.0 * u, items::ENCHANT_NAMES[k], 1.15 * u, name_col);
            let pip = if lvl == 0 { "-".to_string() } else { items::roman(lvl).to_string() };
            self.hud.text(x + 190.0 * u, y + 7.0 * u, &pip, 1.1 * u, if valid { rgba(0.34, 0.18, 0.48, 0.95) } else { rgba(0.45, 0.45, 0.48, 0.7) });
            let status = if !valid {
                "UNSUPPORTED".to_string()
            } else if maxed {
                "MAX LEVEL".to_string()
            } else {
                format!("{} >> {}   {} SHARDS", items::roman(lvl), items::roman(next), cost)
            };
            let scol = if can {
                rgba(0.14, 0.42, 0.12, 0.95)
            } else if valid && !maxed {
                rgba(0.58, 0.16, 0.12, 0.9)
            } else {
                rgba(0.40, 0.40, 0.44, 0.8)
            };
            self.hud.text(x + 240.0 * u, y + 7.0 * u, &status, 1.0 * u, scol);
            if valid && !maxed {
                self.ui_slots.push((x, y, rw, row_h, UiSlot::AnvilEnchant(kind)));
            }
            y += row_h + row_gap;
        }
        // reforging row: rerolls enchantments, keeping total level + 1
        let rf_hover = mx >= px0 + pad && mx <= px0 + pad + rw && my >= y && my <= y + row_h;
        let shards2 = self.player.inv.count(items::ITEM_AMETHYST_SHARD);
        let can_reforge = some.is_some() && shards2 >= 6;
        self.hud.rect(px0 + pad, y, rw, row_h, if rf_hover && can_reforge { rgba(0.30, 0.50, 0.24, 0.32) } else if some.is_some() { rgba(0.0, 0.0, 0.0, 0.16) } else { rgba(0.25, 0.25, 0.25, 0.14) });
        self.hud.frame(px0 + pad, y, rw, row_h, 1.0 * u, if rf_hover && can_reforge { rgba(0.2, 0.4, 0.15, 0.9) } else { rgba(0.0, 0.0, 0.0, 0.3) });
        let rf_col = if some.is_some() { rgba(0.12, 0.12, 0.16, 1.0) } else { rgba(0.42, 0.42, 0.46, 0.8) };
        self.hud.text(px0 + pad + 10.0 * u, y + 7.0 * u, "REFORGE", 1.15 * u, rf_col);
        self.hud.text(px0 + pad + 190.0 * u, y + 7.0 * u, "REROLL ENCHANTS (+1 TOTAL)", 1.0 * u, rgba(0.34, 0.18, 0.48, 0.95));
        self.hud.text(px0 + pad + 400.0 * u, y + 7.0 * u, "6 SHARDS", 1.0 * u, if can_reforge { rgba(0.14, 0.42, 0.12, 0.95) } else { rgba(0.58, 0.16, 0.12, 0.9) });
        if some.is_some() {
            self.ui_slots.push((px0 + pad, y, rw, row_h, UiSlot::AnvilReforge));
        }
        y += row_h + row_gap;
        let hint = "LMB: ENCHANT / REFORGE / TAKE ITEM   -   RMB: PLACE ONE   -   E / ESC: CLOSE";
        self.hud.text_centered(w * 0.5, y + 6.0 * u, hint, 1.1 * u, rgba(1.0, 1.0, 1.0, 0.9));
    }

    fn click_caravan_offer(&mut self, idx: usize) {
        let Some(&(give, get, stock)) = self.caravan_offers.get(idx) else { return };
        if stock == 0 {
            self.toast = Some(("SOLD OUT".into(), 1.4));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        if self.player.inv.count(give.id) < give.count as u32 {
            self.toast = Some(("NOT ENOUGH ITEMS".into(), 1.4));
            self.audio.play(Sfx::CraftFail, None);
            return;
        }
        self.player.inv.remove_item(give.id, give.count as u32);
        if let Some(left) = self.player.inv.add(get) {
            let pos = self.player.pos + Vec3::new(0.0, 1.2, 0.0);
            self.scatter_item(pos, left);
        }
        self.caravan_offers[idx].2 -= 1;
        self.ach("caravan");
        self.audio.play(Sfx::Craft, None);
    }

    fn build_caravan_ui(&mut self, w: f32, h: f32, u: f32) {
        let offers = self.caravan_offers.clone();
        let row_h = 60.0 * u;
        let row_gap = 8.0 * u;
        let pw = 600.0 * u;
        let pad = 16.0 * u;
        let title_h = 40.0 * u;
        let ph = pad + title_h + offers.len() as f32 * (row_h + row_gap) - row_gap + pad;
        let px0 = (w - pw) * 0.5;
        let py0 = (h - ph) * 0.5;
        self.mc_panel(px0, py0, pw, ph, u);
        self.hud.text(px0 + pad, py0 + 9.0 * u, &self.shop_title, 1.6 * u, rgba(0.22, 0.22, 0.22, 1.0));
        let mut y = py0 + pad + title_h;
        let (mx, my) = self.cursor_pos;
        let slot = 40.0 * u;
        for (i, (give, get, stock)) in offers.iter().enumerate() {
            let have = self.player.inv.count(give.id) >= give.count as u32;
            let clickable = *stock > 0 && have;
            let x = px0 + pad;
            let rw = pw - pad * 2.0;
            let hovered = mx >= x && mx <= x + rw && my >= y && my <= y + row_h;
            let fill = if hovered && clickable {
                rgba(0.30, 0.50, 0.24, 0.30)
            } else if *stock == 0 {
                rgba(0.25, 0.25, 25.0 / 255.0, 0.18)
            } else {
                rgba(0.0, 0.0, 0.0, 0.16)
            };
            self.hud.rect(x, y, rw, row_h, fill);
            self.hud.frame(
                x,
                y,
                rw,
                row_h,
                1.0 * u,
                if hovered && clickable { rgba(0.2, 0.4, 0.15, 0.9) } else { rgba(0.0, 0.0, 0.0, 0.35) },
            );
            self.draw_stack_icon(x + 8.0 * u, y + (row_h - slot) * 0.5, slot, u, *give, true);
            self.hud.text(
                x + 56.0 * u,
                y + 8.0 * u,
                &items::item_props(give.id).name,
                1.25 * u,
                rgba(0.10, 0.10, 0.10, 1.0),
            );
            let give_label = if give.count > 1 { format!("x{}", give.count) } else { String::new() };
            self.hud.text(x + 56.0 * u, y + 27.0 * u, &give_label, 1.0 * u, rgba(0.30, 0.30, 0.34, 1.0));
            let (status, col) = if *stock == 0 {
                ("SOLD OUT".to_string(), rgba(0.55, 0.20, 0.08, 1.0))
            } else if have {
                (format!("READY  STOCK {}", stock), rgba(0.14, 0.40, 0.12, 1.0))
            } else {
                (format!("NOT ENOUGH  STOCK {}", stock), rgba(0.62, 0.12, 0.10, 1.0))
            };
            self.hud.text(x + 56.0 * u, y + 41.0 * u, &status, 0.95 * u, col);
            self.hud.text(x + rw * 0.52, y + row_h * 0.5 - 6.0 * u, ">>", 1.8 * u, rgba(0.12, 0.12, 0.12, 0.9));
            let rx = x + rw - 60.0 * u - 160.0 * u;
            self.draw_stack_icon(rx, y + (row_h - slot) * 0.5, slot, u, *get, true);
            self.hud.text(
                rx + 50.0 * u,
                y + 14.0 * u,
                &items::item_props(get.id).name,
                1.25 * u,
                rgba(0.10, 0.10, 0.10, 1.0),
            );
            let get_label = if get.count > 1 { format!("x{}", get.count) } else { String::new() };
            self.hud.text(rx + 50.0 * u, y + 32.0 * u, &get_label, 1.0 * u, rgba(0.25, 0.25, 0.25, 1.0));
            self.ui_slots.push((x, y, rw, row_h, UiSlot::CaravanOffer(i)));
            y += row_h + row_gap;
        }
        let hint = "LMB: TRADE   -   E / ESC: CLOSE";
        self.hud.text_centered(w * 0.5, py0 + ph + 14.0 * u, hint, 1.15 * u, rgba(1.0, 1.0, 1.0, 0.9));
    }

    fn click_trade_offer(&mut self, offer_idx: usize) {
        let InvUi::Trade(key) = self.inv_ui else { return };
        let Some(vi) = self
            .villagers
            .iter()
            .position(|v| v.village == (key.0, key.1) && v.index == key.2)
        else {
            self.close_inventory();
            return;
        };
        let village = (key.0, key.1);
        let rep = self.world.reputation_of(village);
        let result = self.villagers[vi].try_trade(offer_idx, rep, &mut self.player.inv);
        match result {
            Ok(leftover) => {
                if let Some(st) = leftover {
                    let pos = self.player.pos + Vec3::new(0.0, 1.2, 0.0);
                    self.scatter_item(pos, st);
                }
                let st = self.villagers[vi].trades[offer_idx];
                let vidx = self.villagers[vi].index;
                self.world.set_trade_state(village, vidx, offer_idx as u8, st.uses, st.demand);
                let old_rep = rep;
                self.world.add_reputation(village, villagers::REP_TRADE_GAIN);
                self.add_xp(2.5);
                let new_rep = self.world.reputation_of(village);
                if new_rep >= villagers::REP_HONORED && old_rep < villagers::REP_HONORED {
                    self.give_or_drop(ItemStack::new(items::ITEM_DIAMOND, 1));
                    self.give_or_drop(ItemStack::new(items::ITEM_GOLDEN_BREAD, 1));
                    self.toast = Some(("VILLAGE GIFT: HONORED!".into(), 2.0));
                } else if new_rep >= villagers::REP_DISCOUNT && old_rep < villagers::REP_DISCOUNT {
                    self.give_or_drop(ItemStack::new(items::ITEM_GOLD_INGOT, 2));
                    self.give_or_drop(ItemStack::new(items::ITEM_BREAD, 4));
                    self.toast = Some(("VILLAGE GIFT: TRUSTED!".into(), 2.0));
                }
                self.ach("trade");
                self.audio.play(Sfx::Craft, None);
                if let Some(v) = self.villagers.get(vi) {
                    let p = v.pos + Vec3::new(0.0, 1.5, 0.0);
                    self.audio.play(Sfx::VillagerAmbient, Some(p));
                }
            }
            Err(e) => {
                let msg = match e {
                    villagers::TradeError::NotEnough => "NOT ENOUGH ITEMS",
                    villagers::TradeError::OutOfStock => "OUT OF STOCK - RESTOCKING",
                    villagers::TradeError::Refuses => "VILLAGER REFUSES TO TRADE",
                    villagers::TradeError::NoOffer => return,
                };
                self.toast = Some((msg.into(), 1.4));
                self.audio.play(Sfx::CraftFail, None);
            }
        }
    }

    fn build_trade_ui(&mut self, w: f32, h: f32, u: f32, key: (i32, i32, u8)) {
        let Some(v) = self.villagers.iter().find(|v| v.village == (key.0, key.1) && v.index == key.2) else { return };
        let prof = v.profession;
        let trades = v.trades.clone();
        let restock = v.restock_timer;
        let rep = self.world.reputation_of((key.0, key.1));
        let refuses = rep <= villagers::REP_REFUSE;
        let discount = rep >= villagers::REP_DISCOUNT;
        let row_h = 60.0 * u;
        let row_gap = 8.0 * u;
        let pw = 600.0 * u;
        let pad = 16.0 * u;
        let title_h = 46.0 * u;
        let ph = pad + title_h + trades.len() as f32 * (row_h + row_gap) - row_gap + pad;
        let px0 = (w - pw) * 0.5;
        let py0 = (h - ph) * 0.5;
        self.mc_panel(px0, py0, pw, ph, u);
        self.hud.text(px0 + pad, py0 + 9.0 * u, &format!("VILLAGER - {}", prof.name()), 1.6 * u, rgba(0.22, 0.22, 0.22, 1.0));
        let tier = villagers::reputation_tier(rep);
        let rep_note = if refuses {
            format!("{} - REFUSES TO TRADE", tier)
        } else if rep >= villagers::REP_HONORED {
            format!("{} - REPUTATION {} - BIG DISCOUNT (-2)", tier, rep)
        } else if discount {
            format!("{} - REPUTATION {} - DISCOUNT (-1)", tier, rep)
        } else {
            format!("{} - REPUTATION {}", tier, rep)
        };
        let rep_col = if refuses {
            rgba(0.62, 0.12, 0.10, 1.0)
        } else if discount {
            rgba(0.14, 0.40, 0.12, 1.0)
        } else {
            rgba(0.30, 0.30, 0.34, 1.0)
        };
        self.hud.text(px0 + pad, py0 + 27.0 * u, &rep_note, 1.15 * u, rep_col);
        let mut y = py0 + pad + title_h;
        let (mx, my) = self.cursor_pos;
        let slot = 40.0 * u;
        for (i, st) in trades.iter().enumerate() {
            let eff = st.effective_offer(rep);
            let eff_give = villagers::TradeOffer { give_id: st.offer.give_id, give_count: eff.give_count, receive_id: st.offer.receive_id, receive_count: eff.receive_count };
            let exhausted = st.exhausted();
            let have = self.player.inv.count(eff_give.give_id) >= eff_give.give_count as u32;
            let clickable = !exhausted && !refuses && have;
            let x = px0 + pad;
            let rw = pw - pad * 2.0;
            let hovered = mx >= x && mx <= x + rw && my >= y && my <= y + row_h;
            let fill = if hovered && clickable {
                rgba(0.30, 0.50, 0.24, 0.30)
            } else if exhausted || refuses {
                rgba(0.25, 0.25, 0.25, 0.18)
            } else {
                rgba(0.0, 0.0, 0.0, 0.16)
            };
            self.hud.rect(x, y, rw, row_h, fill);
            self.hud.frame(x, y, rw, row_h, 1.0 * u, if hovered && clickable { rgba(0.2, 0.4, 0.15, 0.9) } else { rgba(0.0, 0.0, 0.0, 0.35) });
            // what the player gives (effective price)
            self.draw_stack_icon(x + 8.0 * u, y + (row_h - slot) * 0.5, slot, u, eff_give.give_stack(), true);
            self.hud.text(x + 56.0 * u, y + 8.0 * u, &eff_give.give_label(), 1.25 * u, rgba(0.10, 0.10, 0.10, 1.0));
            let (status, col) = if refuses {
                ("REFUSES TO TRADE".to_string(), rgba(0.62, 0.12, 0.10, 1.0))
            } else if exhausted {
                (format!("OUT OF STOCK - RESTOCKING {}S", restock.max(0.0).ceil() as i32), rgba(0.55, 0.20, 0.08, 1.0))
            } else if have {
                ("READY".to_string(), rgba(0.14, 0.40, 0.12, 1.0))
            } else {
                ("NOT ENOUGH".to_string(), rgba(0.62, 0.12, 0.10, 1.0))
            };
            self.hud.text(x + 56.0 * u, y + 27.0 * u, &status, 1.0 * u, col);
            let mut meta = format!("USES {}/{}", st.uses_left(), st.max_uses);
            if st.demand > 0 {
                meta.push_str(&format!("  DEMAND +{}", st.demand));
            }
            self.hud.text(x + 56.0 * u, y + 41.0 * u, &meta, 0.95 * u, rgba(0.28, 0.28, 0.32, 1.0));
            // arrow
            self.hud.text(x + rw * 0.52, y + row_h * 0.5 - 6.0 * u, ">>", 1.8 * u, rgba(0.12, 0.12, 0.12, 0.9));
            // what the player receives
            let rx = x + rw - 60.0 * u - 160.0 * u;
            self.draw_stack_icon(rx, y + (row_h - slot) * 0.5, slot, u, st.offer.receive_stack(), true);
            self.hud.text(rx + 50.0 * u, y + 14.0 * u, &st.offer.receive_label(), 1.25 * u, rgba(0.10, 0.10, 0.10, 1.0));
            self.hud.text(rx + 50.0 * u, y + 32.0 * u, "YOU GET", 1.0 * u, rgba(0.25, 0.25, 0.25, 1.0));
            self.ui_slots.push((x, y, rw, row_h, UiSlot::TradeOffer(i)));
            y += row_h + row_gap;
        }
        let hint = "LMB: TRADE   -   E / ESC: CLOSE";
        self.hud.text_centered(w * 0.5, py0 + ph + 14.0 * u, hint, 1.15 * u, rgba(1.0, 1.0, 1.0, 0.9));
    }

    fn build_hud(&mut self, w: f32, h: f32) {
        let u = (h / 720.0).clamp(0.55, 3.0);
        self.hud.begin(w, h);
        self.menu_buttons.clear();
        self.menu_hover = None;
        self.ui_slots.clear();
        self.pause_sliders.clear();
        self.ui_hover_label = None;
        self.preview_rect = None;
        if self.loading.is_some() {
            self.build_loading_hud(w, h, u);
            return;
        }
        if self.dead {
            self.build_death_hud(w, h, u);
            return;
        }
        if self.in_menu {
            if self.in_skin_editor {
                self.build_skin_editor_hud(w, h, u);
            } else if self.in_lan_menu {
                self.build_lan_hud(w, h, u);
            } else if self.in_worlds_menu {
                self.build_worlds_hud(w, h, u);
            } else if self.in_mods_menu {
                self.build_mods_hud(w, h, u);
            } else if self.in_settings_menu {
                self.build_settings_hud(w, h, u);
            } else {
                self.build_menu_hud(w, h, u);
            }
            return;
        }
        if !self.playing && !self.inventory_open {
            self.build_pause_hud(w, h, u);
            return;
        }
        let white = rgba(1.0, 1.0, 1.0, 1.0);

        // (underwater tint and damage flash are now handled by the post-processing shader)

        // crosshair
        let cx = w * 0.5;
        let cy = h * 0.5;
        self.hud.rect(cx - 10.0 * u, cy - 1.5 * u, 20.0 * u, 3.0 * u, rgba(1.0, 1.0, 1.0, 0.8));
        self.hud.rect(cx - 1.5 * u, cy - 10.0 * u, 3.0 * u, 20.0 * u, rgba(1.0, 1.0, 1.0, 0.8));

        // break progress bar
        if self.breaking.is_some() && self.break_progress > 0.0 {
            let bw = 90.0 * u;
            let bh = 8.0 * u;
            let bx = cx - bw * 0.5;
            let by = cy + 26.0 * u;
            self.hud.rect(bx, by, bw, bh, rgba(0.0, 0.0, 0.0, 0.6));
            self.hud.rect(bx, by, bw * self.break_progress.clamp(0.0, 1.0), bh, rgba(1.0, 1.0, 1.0, 0.92));
        }

        // compass / clock readouts when carried
        {
            let has = |id: u16| self.player.inv.slots.iter().flatten().any(|s| s.id == id) || self.player.held().map_or(false, |s| s.id == id);
            let mut uy = 18.0 * u;
            if has(items::ITEM_COMPASS) {
                let dx = self.player.spawn.x - self.player.pos.x;
                let dz = self.player.spawn.z - self.player.pos.z;
                let dist = (dx * dx + dz * dz).sqrt();
                let dir = items::compass_direction(dx, dz);
                self.hud.text(18.0 * u, uy, &format!("COMPASS: SPAWN {} {:.0}m", dir, dist), 1.25 * u, rgba(1.0, 0.96, 0.82, 0.92));
                uy += 18.0 * u;
            }
            if has(items::ITEM_CLOCK) {
                self.hud.text(18.0 * u, uy, &format!("CLOCK: {}", items::clock_label(self.world.time, DAY_LENGTH)), 1.25 * u, rgba(1.0, 0.96, 0.82, 0.92));
                uy += 18.0 * u;
            }
            if has(items::ITEM_MAP) {
                let p = self.player.pos;
                self.hud.text(18.0 * u, uy, &format!("MAP: X {:.0}  Y {:.0}  Z {:.0}", p.x, p.y, p.z), 1.25 * u, rgba(0.86, 0.95, 0.82, 0.92));
                uy += 18.0 * u;
            }
            let fx: Vec<String> = (0..5)
                .filter(|&i| self.player.effects[i] > 0.0)
                .map(|i| format!("{} {}s", items::EFFECT_NAMES[i], self.player.effects[i].ceil() as i32))
                .collect();
            if !fx.is_empty() {
                self.hud.text(18.0 * u, uy, &fx.join("  "), 1.2 * u, rgba(0.72, 0.96, 0.88, 0.95));
            }
        }
        // epoch indicator in the top-right corner
        {
            let cur = crate::epochs::current(|k| self.world.has_achievement(k));
            let e = &crate::epochs::EPOCHS[cur as usize];
            let line1 = format!("EPOCH: {}", e.name);
            let w1 = Hud::text_width(&line1, 1.25 * u) - 1.25 * u;
            self.hud.text(w - 18.0 * u - w1, 18.0 * u, &line1, 1.25 * u, rgba(1.0, 0.90, 0.55, 0.95));
            if let Some((done, total, missing, next_name)) = crate::epochs::next_progress(cur, |k| self.world.has_achievement(k)) {
                let goal = crate::achievements::def(missing).map(|a| a.name).unwrap_or(missing);
                let line2 = format!("NEXT: {} {}/{} - {}", next_name, done, total, goal);
                let w2 = Hud::text_width(&line2, 0.95 * u) - 0.95 * u;
                self.hud.text(w - 18.0 * u - w2, 36.0 * u, &line2, 0.95 * u, rgba(0.86, 0.90, 0.96, 0.82));
            }
        }

        // "need a better pickaxe" hint under the crosshair
        if let Some(req) = self.break_need_hint {
            self.hud.text_centered(cx, cy + 44.0 * u, &format!("NEED {} OR BETTER", req), 1.5 * u, rgba(1.0, 0.86, 0.40, 0.95));
        }

        // hotbar
        let slot = 46.0 * u;
        let gap = 4.0 * u;
        let total = 9.0 * slot + 8.0 * gap;
        let x0 = (w - total) * 0.5;
        let y0 = h - slot - 14.0 * u;
        let survival = self.player.mode == GameMode::Survival;
        self.hud.rect(x0 - 6.0 * u, y0 - 6.0 * u, total + 12.0 * u, slot + 12.0 * u, rgba(0.0, 0.0, 0.0, 0.42));
        for i in 0..9 {
            let sx = x0 + i as f32 * (slot + gap);
            self.hud.rect(sx, y0, slot, slot, rgba(0.10, 0.10, 0.12, 0.62));
            if let Some(st) = self.player.inv.slots[i] {
                self.draw_stack_icon(sx, y0, slot, u, st, survival);
            }
            if i == self.player.selected {
                self.hud.frame(sx - 2.0 * u, y0 - 2.0 * u, slot + 4.0 * u, slot + 4.0 * u, 2.5 * u, rgba(1.0, 1.0, 1.0, 0.95));
            } else {
                self.hud.frame(sx, y0, slot, slot, 1.5 * u, rgba(0.0, 0.0, 0.0, 0.55));
            }
        }
        // selected item name
        let sel_name = match self.player.held() {
            Some(st) => {
                if survival && st.count > 1 { format!("{} x{}", items::item_props(st.id).name, st.count) } else { items::item_props(st.id).name.to_string() }
            }
            None => String::new(),
        };
        if !sel_name.is_empty() {
            self.hud.text_centered(w * 0.5, y0 - 56.0 * u, &sel_name, 1.5 * u, rgba(1.0, 1.0, 1.0, 0.92));
        }

        // hearts + hunger (survival only)
        let heart_px = 2.1 * u;
        let heart_w = 9.0 * heart_px + 3.0 * u;
        let hy = y0 - 34.0 * u;
        if survival {
            let hp = self.player.health;
            for i in 0..10 {
                let fill = ((hp - i as f32 * 2.0) / 2.0).clamp(0.0, 1.0);
                self.hud.heart(x0 + i as f32 * heart_w, hy, heart_px, fill);
            }
            let hunger = self.player.hunger;
            let fx0 = x0 + total - 10.0 * heart_w + 3.0 * u;
            for i in 0..10 {
                let fill = ((hunger - i as f32 * 2.0) / 2.0).clamp(0.0, 1.0);
                self.hud.food(fx0 + i as f32 * heart_w, hy, heart_px, fill);
            }
        }

        // xp / level bar
        {
            let need = crate::player::Player::xp_needed(self.player.level).max(1.0);
            let frac = (self.player.xp / need).clamp(0.0, 1.0);
            let xw = 180.0 * u;
            let xh = 4.0 * u;
            let xx = (w - xw) * 0.5;
            let xy = y0 - 23.0 * u;
            self.hud.rect(xx - 1.5 * u, xy - 1.5 * u, xw + 3.0 * u, xh + 3.0 * u, rgba(0.0, 0.0, 0.0, 0.55));
            self.hud.rect(xx, xy, xw, xh, rgba(0.10, 0.16, 0.10, 0.9));
            self.hud.rect(xx, xy, xw * frac, xh, rgba(0.42, 0.82, 0.30, 0.96));
            let lvl_txt = format!("LV {}", self.player.level);
            self.hud.text(xx + xw + 8.0 * u, xy - 4.0 * u, &lvl_txt, 0.85 * u, rgba(0.80, 1.0, 0.70, 0.92));
        }

        // mana bar (survival)
        if survival {
            let mw = 180.0 * u;
            let mh = 5.0 * u;
            let mx = (w - mw) * 0.5;
            let my = y0 - 14.0 * u;
            let frac = (self.player.mana / crate::magic::MANA_MAX).clamp(0.0, 1.0);
            self.hud.rect(mx - 1.5 * u, my - 1.5 * u, mw + 3.0 * u, mh + 3.0 * u, rgba(0.0, 0.0, 0.0, 0.55));
            self.hud.rect(mx, my, mw, mh, rgba(0.10, 0.12, 0.22, 0.9));
            self.hud.rect(mx, my, mw * frac, mh, rgba(0.32, 0.58, 1.0, 0.96));
            let label = format!("MANA {:.0}", self.player.mana);
            self.hud.text(mx + mw + 8.0 * u, my - 4.0 * u, &label, 0.85 * u, rgba(0.72, 0.86, 1.0, 0.92));
        }

        // remote player name tags (projected from world space)
        if !self.remote_players.is_empty() {
            let vp = self.hud_vp;
            let eye = self.player.eye();
            for p in &self.remote_players {
                let clip = vp * glam::Vec4::new(p.x, p.y + 2.15, p.z, 1.0);
                if clip.w > 0.01 {
                    let nx = clip.x / clip.w;
                    let ny = clip.y / clip.w;
                    if nx.abs() < 1.0 && ny.abs() < 1.0 {
                        let dist = (Vec3::new(p.x, p.y, p.z) - eye).length();
                        if dist < 48.0 {
                            let sx = (nx * 0.5 + 0.5) * w;
                            let sy = (0.5 - ny * 0.5) * h;
                            let label = if p.health < 19.5 {
                                format!("{}  {:.0} HP", p.name, p.health.max(0.0))
                            } else {
                                p.name.clone()
                            };
                            let sc = 1.05 * u;
                            let tw = Hud::text_width(&label, sc) - sc;
                            self.hud.text_shadow(sx - tw * 0.5, sy - 10.0 * u, &label, sc, rgba(1.0, 1.0, 1.0, 0.92));
                        }
                    }
                }
            }
        }

        // wandering NPC name tags
        if !self.wanderers.is_empty() {
            let vp = self.hud_vp;
            let eye = self.player.eye();
            for npcw in &self.wanderers {
                let clip = vp * glam::Vec4::new(npcw.pos.x, npcw.pos.y + 2.15, npcw.pos.z, 1.0);
                if clip.w > 0.01 {
                    let nx = clip.x / clip.w;
                    let ny = clip.y / clip.w;
                    if nx.abs() < 1.0 && ny.abs() < 1.0 {
                        let dist = (npcw.pos - eye).length();
                        if dist < 40.0 {
                            let sx = (nx * 0.5 + 0.5) * w;
                            let sy = (0.5 - ny * 0.5) * h;
                            let label = npcw.name();
                            let sc = 1.0 * u;
                            let tw = Hud::text_width(label, sc) - sc;
                            self.hud.text_shadow(sx - tw * 0.5, sy - 10.0 * u, label, sc, rgba(1.0, 0.92, 0.65, 0.92));
                        }
                    }
                }
            }
        }

        // chat log (bottom-left) and input line
        if !self.chat_log.is_empty() {
            let bx = 16.0 * u;
            let mut cy = y0 - 30.0 * u - self.chat_log.len() as f32 * 20.0 * u;
            for (msg, t) in &self.chat_log {
                let a = t.clamp(0.0, 1.0);
                self.hud.text_shadow(bx, cy, msg, 1.1 * u, rgba(1.0, 1.0, 1.0, 0.92 * a));
                cy += 20.0 * u;
            }
        }
        if self.chat_open {
            let cw = 560.0 * u;
            let ch = 26.0 * u;
            let cx0 = (w - cw) * 0.5;
            let cy0 = h - 66.0 * u;
            self.hud.rect(cx0, cy0, cw, ch, rgba(0.0, 0.0, 0.0, 0.68));
            self.hud.frame(cx0, cy0, cw, ch, 1.0 * u, rgba(1.0, 1.0, 1.0, 0.45));
            let txt = format!("CHAT: {}_", self.chat_input);
            self.hud.text(cx0 + 8.0 * u, cy0 + 6.0 * u, &txt, 1.15 * u, rgba(1.0, 1.0, 1.0, 0.95));
        }

        // toast
        if let Some((msg, time_left)) = &self.toast {
            let a = time_left.clamp(0.0, 1.0);
            let ty = y0 - 78.0 * u;
            self.hud.text_centered(w * 0.5, ty, msg, 1.6 * u, rgba(1.0, 0.95, 0.7, a));
        }

        if self.in_achievements {
            self.build_achievements_hud(w, h, u);
        }
        if self.in_skills {
            self.build_skills_hud(w, h, u);
        }
        // inventory / crafting / furnace / creative screens
        if self.inventory_open {
            self.hud.rect(0.0, 0.0, w, h, rgba(0.0, 0.0, 0.0, 0.55));
            match self.inv_ui {
                InvUi::Creative => self.build_creative_ui(w, h, u),
                InvUi::Survival { table } => self.build_survival_ui(w, h, u, table),
                InvUi::Furnace(pos) => self.build_furnace_ui(w, h, u, pos),
                InvUi::Chest(pos) => self.build_chest_ui(w, h, u, pos),
                InvUi::Trade(key) => self.build_trade_ui(w, h, u, key),
                InvUi::Backpack => self.build_backpack_ui(w, h, u),
                InvUi::Caravan => self.build_caravan_ui(w, h, u),
                InvUi::Anvil => self.build_anvil_ui(w, h, u),
                InvUi::Quests => self.build_quests_ui(w, h, u),
                InvUi::Dialogue => self.build_dialogue_ui(w, h, u),
                InvUi::None => {}
            }
            // highlighted slots while dragging a stack across the inventory
            if let Some(d) = &self.drag {
                let targets = d.slots.clone();
                let rects: Vec<(f32, f32, f32, f32)> = self
                    .ui_slots
                    .iter()
                    .filter(|(_, _, _, _, s)| targets.contains(s))
                    .map(|(x, y, w, h, _)| (*x, *y, *w, *h))
                    .collect();
                for (rx, ry, rw, rh) in rects {
                    self.hud.frame(rx - 1.0 * u, ry - 1.0 * u, rw + 2.0 * u, rh + 2.0 * u, 2.0 * u, rgba(0.80, 0.95, 0.55, 0.95));
                }
            }
            // the stack currently held at the cursor
            if let Some(hs) = self.held_stack {
                let (mx, my) = self.cursor_pos;
                let size = 32.0 * u;
                let p = items::item_props(hs.id);
                self.hud.tile(mx - size * 0.5, my - size * 0.5, size, size, p.tile, white);
                if hs.count > 1 {
                    let txt = format!("{}", hs.count);
                    let sc = 1.3 * u;
                    let tw = Hud::text_width(&txt, sc) - sc;
                    self.hud.text_shadow(mx + size * 0.5 - tw - 2.0 * u, my + size * 0.5 - 10.0 * u, &txt, sc, white);
                }
            }
            if let Some(label) = self.ui_hover_label.clone() {
                self.hud.text_centered(w * 0.5, h - 28.0 * u, &label, 1.25 * u, rgba(1.0, 0.95, 0.7, 0.95));
            }
        }

        // debug overlay
        if self.debug {
            let mut lines: Vec<String> = Vec::new();
            lines.push(format!("MAINCRAFTRUST 0.2   FPS {}   FRAME {:.1}MS AVG / {:.1}MS MAX", self.fps.round() as i32, self.frame_ms_avg, self.frame_ms_max));
            let p = self.player.pos;
            lines.push(format!("XYZ {:.1} / {:.1} / {:.1}", p.x, p.y, p.z));
            let cx = p.x.floor() as i32 >> 4;
            let cz = p.z.floor() as i32 >> 4;
            lines.push(format!("CHUNK {} {}   LOADED {}   MESHED {}", cx, cz, self.world.chunks.len(), self.gpu_chunks.len()));
            let col = self.world.column_info(p.x.floor() as i32, p.z.floor() as i32);
            lines.push(format!("BIOME {}   SURFACE Y {}   SEED {}", col.biome.name(), col.height, self.world.seed));
            lines.push(format!(
                "SEASON {} ({:.0}%)   WEATHER {:?}   YEAR {}",
                self.world.season().name(),
                self.world.season_progress() * 100.0,
                self.world.weather(),
                self.world.year_count() + 1
            ));
            lines.push(format!("LOOK YAW {:.1} PITCH {:.1}", self.player.yaw.to_degrees(), self.player.pitch.to_degrees()));
            let day = (self.world.time / DAY_LENGTH) as f32;
            let hours = day * 24.0;
            let daylight = self.world.daylight();
            lines.push(format!("TIME {:02}:{:02}   DAYLIGHT {:.2}   FLYING {}   GROUND {}", hours as i32, (hours.fract() * 60.0) as i32, daylight, self.player.flying, self.player.on_ground));
            lines.push(format!("HEALTH {:.0}/20   HUNGER {:.0}/20   MODE {:?}", self.player.health, self.player.hunger, self.player.mode));
            lines.push(format!(
                "LEVEL {}   XP {:.0}/{:.0}   SKILL POINTS {}   SKILLS {:?}",
                self.player.level,
                self.player.xp,
                crate::player::Player::xp_needed(self.player.level),
                self.player.skill_points,
                self.player.skills
            ));
            lines.push(format!("WATER {}   PARTICLES {}   ITEMS {}   MOBS {}", self.player.in_water, self.particles.len(), self.item_entities.len(), self.mobs.len()));
            if let Some((name, pos)) = &self.debug_target {
                lines.push(format!("TARGET {} @ {} {} {}", name, pos.x, pos.y, pos.z));
            } else {
                lines.push("TARGET NONE".to_string());
            }
            let hostile = self.mobs.iter().filter(|m| m.kind.hostile()).count();
            lines.push(format!("MOBS {} (HOSTILE {})", self.mobs.len(), hostile));
            if let Some((name, hp, dist)) = &self.debug_mob {
                lines.push(format!("MOB TARGET {} {:.0}HP {:.1}M", name, hp, dist));
            }
            for (i, line) in lines.iter().enumerate() {
                self.hud.text_shadow(10.0 * u, 10.0 * u + i as f32 * 13.0 * u, line, 1.25 * u, rgba(1.0, 1.0, 1.0, 0.95));
            }
        }
    }
}

fn make_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    vs: &str,
    fs: &str,
    vb_layout: Option<wgpu::VertexBufferLayout<'static>>,
    topology: wgpu::PrimitiveTopology,
    cull: Option<wgpu::Face>,
    depth_write: bool,
    depth_compare: wgpu::CompareFunction,
    blend: Option<wgpu::BlendState>,
    sample_count: u32,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let buffers: &[wgpu::VertexBufferLayout<'static>] = match &vb_layout {
        Some(l) => std::slice::from_ref(l),
        None => &[],
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(vs),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vs),
            compilation_options: Default::default(),
            buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: cull,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: depth_write,
            depth_compare,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview: None,
        cache: None,
    })
}

fn create_targets(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
    sample_count: u32,
) -> (wgpu::TextureView, Option<wgpu::TextureView>, wgpu::TextureView) {
    let extent = wgpu::Extent3d { width: config.width, height: config.height, depth_or_array_layers: 1 };
    let depth = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth"),
        size: extent,
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let resolve = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene_resolve"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let msaa = if sample_count > 1 {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("scene_msaa"),
            size: extent,
            mip_level_count: 1,
            sample_count,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        Some(tex.create_view(&Default::default()))
    } else {
        None
    };
    (depth.create_view(&Default::default()), msaa, resolve.create_view(&Default::default()))
}

fn create_model_depth(device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("model_depth"),
        size: wgpu::Extent3d { width: config.width, height: config.height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    tex.create_view(&Default::default())
}

fn make_scene_bind_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, scene_view: &wgpu::TextureView, bloom_view: &wgpu::TextureView, sampler: &wgpu::Sampler) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene_bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(scene_view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(bloom_view) },
        ],
    })
}

fn make_bloom_bind_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, view: &wgpu::TextureView, sampler: &wgpu::Sampler) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("bloom_bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
        ],
    })
}

fn create_bloom_targets(device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) -> (wgpu::TextureView, wgpu::TextureView) {
    let bw = (config.width / 2).max(1);
    let bh = (config.height / 2).max(1);
    let make = |label: &str| -> wgpu::TextureView {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: bw, height: bh, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        tex.create_view(&Default::default())
    };
    (make("bloom_a"), make("bloom_b"))
}

/// Append small rotating cubes for dropped item entities to the shared dynamic mesh buffers.
/// Rotate a camera-space point around `pivot` by pitch (x), yaw (y) and roll (z).
fn cam_rot_about(p: Vec3, pivot: Vec3, rx: f32, ry: f32, rz: f32) -> Vec3 {
    let mut q = p - pivot;
    if rx != 0.0 {
        let (s, c) = rx.sin_cos();
        q = Vec3::new(q.x, q.y * c - q.z * s, q.y * s + q.z * c);
    }
    if ry != 0.0 {
        let (s, c) = ry.sin_cos();
        q = Vec3::new(q.x * c + q.z * s, q.y, -q.x * s + q.z * c);
    }
    if rz != 0.0 {
        let (s, c) = rz.sin_cos();
        q = Vec3::new(q.x * c - q.y * s, q.x * s + q.y * c, q.z);
    }
    pivot + q
}

/// One textured box in camera-local space (x = right, y = up, z = forward), rotated about
/// `pivot` then mapped to world space with the camera basis.
fn push_cam_box(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    fwd: Vec3,
    center: Vec3,
    size: Vec3,
    pivot: Vec3,
    rx: f32,
    ry: f32,
    rz: f32,
    tiles: [u8; 6],
) {
    for d in 0..6 {
        if verts.len() + 4 > HAND_V_CAP || indices.len() + 6 > HAND_I_CAP {
            return;
        }
        let corners = CORNERS[d];
        let uv_set = if d == 2 || d == 3 { FLAT_UV } else { SIDE_UV };
        let start = verts.len() as u32;
        for k in 0..4 {
            let c = corners[k];
            let p = Vec3::new(
                center.x + (c[0] as f32 - 0.5) * size.x,
                center.y + (c[1] as f32 - 0.5) * size.y,
                center.z + (c[2] as f32 - 0.5) * size.z,
            );
            let q = cam_rot_about(p, pivot, rx, ry, rz);
            let wp = eye + right * q.x + up * q.y + fwd * q.z;
            verts.push(Vertex {
                pos: [wp.x, wp.y, wp.z],
                uv: mesh::tile_uv(tiles[d], uv_set[k][0], uv_set[k][1]),
                light: FACE_SHADE[d] * 1.08,
                wave: 0.0,
                sky: 0.88,
                blk: 0.18,
            });
        }
        indices.extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
    }
}

/// First-person viewmodel: blocky right arm (sleeve + skin + fist) and the held item, animated
/// with walk bob, idle sway, equip raise and a smooth arc swing on use/attack.
fn append_viewmodel(
    player: &crate::player::Player,
    tick: f32,
    swing: f32,
    equip: f32,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    fwd: Vec3,
) {
    use crate::atlas::t;
    let walk = player.view_bob;
    let ph = player.walk_phase;
    let bob_x = ph.sin() * 0.020 * walk;
    let bob_y = -(0.5 - 0.5 * (ph * 2.0).cos()) * 0.028 * walk;
    let idle_x = (tick * 1.35).sin() * 0.005;
    let idle_y = (tick * 1.7).cos() * 0.005;
    // swing: hand_swing runs 1 -> 0; map it to a smooth 0 -> 1 -> 0 arc
    let s = (1.0 - swing.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    let arc = (s * std::f32::consts::PI).sin();
    // equip: item starts low and rises
    let e = equip.clamp(0.0, 1.0);
    let drop = e * e;
    let base = Vec3::new(
        bob_x + idle_x - arc * 0.035,
        bob_y + idle_y - drop * 0.42 - arc * 0.085,
        arc * 0.07,
    );
    let pivot = Vec3::new(0.44, -0.50, 0.40);
    let rx = -arc * 1.05 + drop * 0.55;
    let ry = arc * 0.22;
    let rz = -arc * 0.42 - drop * 0.35;
    let pv = pivot + base;

    // sleeve, forearm and fist
    push_cam_box(verts, indices, eye, right, up, fwd,
        Vec3::new(0.47, -0.53, 0.42) + base, Vec3::new(0.19, 0.19, 0.26), pv, rx, ry, rz, [t::PLAYER_SHIRT; 6]);
    push_cam_box(verts, indices, eye, right, up, fwd,
        Vec3::new(0.42, -0.40, 0.58) + base, Vec3::new(0.15, 0.15, 0.34), pv, rx, ry, rz, [t::PLAYER_SKIN; 6]);
    push_cam_box(verts, indices, eye, right, up, fwd,
        Vec3::new(0.37, -0.31, 0.76) + base, Vec3::new(0.17, 0.17, 0.17), pv, rx, ry, rz, [t::PLAYER_SKIN; 6]);

    if let Some(stack) = player.held() {
        if let Some(block_id) = items::block_of_item(stack.id) {
            let d = def(block_id);
            let tiles = [d.side, d.side, d.top, d.bottom, d.side, d.side];
            let c = Vec3::new(0.31, -0.17, 0.86);
            push_cam_box(verts, indices, eye, right, up, fwd, c + base, Vec3::new(0.27, 0.27, 0.27),
                pv, rx - arc * 0.45, ry + 0.62, rz + arc * 0.25, tiles);
        } else {
            // flat card showing the item's icon texture, tilted like a held tool
            let tile = items::item_props(stack.id).tile;
            let c = Vec3::new(0.27, -0.13, 0.88);
            push_cam_box(verts, indices, eye, right, up, fwd, c + base, Vec3::new(0.36, 0.36, 0.04),
                pv, rx - arc * 0.5 + 0.12, ry - 0.30, rz + 0.40 + arc * 0.25, [tile; 6]);
        }
    }
}

fn append_item_entities(entities: &[ItemEntity], verts: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    for e in entities {
        let tile = items::item_props(e.item.id).tile;
        let s = 0.125f32;
        let ang = e.age * 1.9 + (e.pos.x + e.pos.z) as f32;
        let (sa, ca) = ang.sin_cos();
        let bob = (e.age * 2.4 + e.pos.x as f32).sin() * 0.045;
        let base = e.pos + Vec3::new(0.0, bob, 0.0);
        for d in 0..6 {
            let corners = CORNERS[d];
            let uv_set = if d == 2 || d == 3 { FLAT_UV } else { SIDE_UV };
            let start = verts.len() as u32;
            if start + 4 > 65000 {
                return;
            }
            for k in 0..4 {
                let c = corners[k];
                let lx = (c[0] as f32 - 0.5) * 2.0 * s;
                let ly = (c[1] as f32 - 0.5) * 2.0 * s;
                let lz = (c[2] as f32 - 0.5) * 2.0 * s;
                let wx = lx * ca + lz * sa;
                let wz = -lx * sa + lz * ca;
                verts.push(Vertex {
                    pos: [base.x + wx, base.y + ly, base.z + wz],
                    uv: mesh::tile_uv(tile, uv_set[k][0], uv_set[k][1]),
                    light: FACE_SHADE[d] * 1.05,
                    wave: 0.0,
                    sky: 1.0,
                    blk: 0.0,
                });
            }
            indices.extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
        }
    }
    let _ = DIRS;
}

fn yaw_offset(center: Vec3, yaw: f32, ox: f32, oy: f32, oz: f32) -> Vec3 {
    let (sa, ca) = yaw.sin_cos();
    Vec3::new(center.x + ox * ca + oz * sa, center.y + oy, center.z - ox * sa + oz * ca)
}

fn push_dyn_box(verts: &mut Vec<Vertex>, indices: &mut Vec<u32>, center: Vec3, size: [f32; 3], yaw: f32, tile: u8) {
    if verts.len() + 24 > 65000 {
        return;
    }
    let (sa, ca) = yaw.sin_cos();
    for d in 0..6 {
        let corners = CORNERS[d];
        let uv_set = if d == 2 || d == 3 { FLAT_UV } else { SIDE_UV };
        let start = verts.len() as u32;
        for k in 0..4 {
            let cc = corners[k];
            let lx = (cc[0] as f32 - 0.5) * size[0];
            let ly = (cc[1] as f32 - 0.5) * size[1];
            let lz = (cc[2] as f32 - 0.5) * size[2];
            let wx = lx * ca + lz * sa;
            let wz = -lx * sa + lz * ca;
            verts.push(Vertex {
                pos: [center.x + wx, center.y + ly, center.z + wz],
                uv: mesh::tile_uv(tile, uv_set[k][0], uv_set[k][1]),
                light: FACE_SHADE[d] * 1.05,
                wave: 0.0,
                sky: 1.0,
                blk: 0.0,
            });
        }
        indices.extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
    }
}

/// Box rotated around yaw (Y) and then rolled around its local X axle (wheels).
fn push_dyn_box_roll(verts: &mut Vec<Vertex>, indices: &mut Vec<u32>, center: Vec3, size: [f32; 3], yaw: f32, roll: f32, tile: u8) {
    if verts.len() + 24 > 65000 {
        return;
    }
    let (sa, ca) = yaw.sin_cos();
    let (sr, cr) = roll.sin_cos();
    for d in 0..6 {
        let corners = CORNERS[d];
        let uv_set = if d == 2 || d == 3 { FLAT_UV } else { SIDE_UV };
        let start = verts.len() as u32;
        for k in 0..4 {
            let cc = corners[k];
            let lx = (cc[0] as f32 - 0.5) * size[0];
            let ly0 = (cc[1] as f32 - 0.5) * size[1];
            let lz0 = (cc[2] as f32 - 0.5) * size[2];
            let ly = ly0 * cr - lz0 * sr;
            let lz = ly0 * sr + lz0 * cr;
            let wx = lx * ca + lz * sa;
            let wz = -lx * sa + lz * ca;
            verts.push(Vertex {
                pos: [center.x + wx, center.y + ly, center.z + wz],
                uv: mesh::tile_uv(tile, uv_set[k][0], uv_set[k][1]),
                light: FACE_SHADE[d] * 1.05,
                wave: 0.0,
                sky: 1.0,
                blk: 0.0,
            });
        }
        indices.extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
    }
}

/// Wandering trader caravan: a covered wagon with rolling spoked wheels, striped awning,
/// cargo, a harnessed pack horse that steps as it pulls, and two traders walking alongside.
fn append_caravans(caravan: &Option<Caravan>, verts: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    use crate::atlas::t;
    let Some(c) = caravan else { return };
    let yaw = c.yaw;
    let ph = c.phase;
    let put = |verts: &mut Vec<Vertex>, indices: &mut Vec<u32>, x: f32, y: f32, z: f32, size: [f32; 3], tile: u8| {
        push_dyn_box(verts, indices, yaw_offset(c.pos, yaw, x, y, z), size, yaw, tile);
    };

    // ---- wagon bed, rails and undercarriage ----
    put(verts, indices, 0.0, 0.60, 0.0, [1.10, 0.42, 1.78], t::PLANKS);
    put(verts, indices, -0.56, 0.84, 0.0, [0.07, 0.14, 1.80], t::LOG_TOP);
    put(verts, indices, 0.56, 0.84, 0.0, [0.07, 0.14, 1.80], t::LOG_TOP);
    put(verts, indices, 0.0, 0.84, 0.90, [1.14, 0.14, 0.07], t::LOG_TOP);
    put(verts, indices, 0.0, 0.84, -0.90, [1.14, 0.14, 0.07], t::LOG_TOP);
    put(verts, indices, 0.0, 0.36, 0.0, [0.95, 0.10, 1.55], t::LEG_DARK);
    // cargo: crates and sacks tucked under the awning
    put(verts, indices, -0.30, 0.97, -0.48, [0.34, 0.30, 0.34], t::CRAFT_TOP);
    put(verts, indices, -0.28, 0.93, 0.28, [0.30, 0.26, 0.30], t::BARREL);
    put(verts, indices, 0.30, 0.93, 0.62, [0.28, 0.24, 0.28], t::WOOL_WHITE + 2);
    put(verts, indices, 0.32, 0.94, -0.50, [0.26, 0.26, 0.26], t::LEAVES);

    // ---- rolling spoked wheels (axle along local X) ----
    let roll = ph * 1.35;
    for (wx, wz) in [(-0.64f32, 0.55f32), (0.64, 0.55), (-0.64, -0.55), (0.64, -0.55)] {
        let wc = yaw_offset(c.pos, yaw, wx, 0.36, wz);
        push_dyn_box_roll(verts, indices, wc, [0.08, 0.68, 0.14], yaw, roll, t::LOG_TOP);
        push_dyn_box_roll(verts, indices, wc, [0.08, 0.14, 0.68], yaw, roll, t::LOG_TOP);
        push_dyn_box_roll(verts, indices, wc, [0.11, 0.16, 0.16], yaw, roll, t::IRON_INGOT);
    }

    // ---- awning posts and striped cloth roof ----
    for (px, pz) in [(-0.50f32, -0.74f32), (0.50, -0.74), (-0.50, 0.74), (0.50, 0.74)] {
        put(verts, indices, px, 1.06, pz, [0.08, 0.48, 0.08], t::PLANKS);
    }
    for k in 0..5 {
        let z = -0.68 + k as f32 * 0.34;
        let tile = if k % 2 == 0 { atlas::t::WOOL_WHITE + 1 } else { t::WOOL_WHITE };
        put(verts, indices, 0.0, 1.34, z, [1.16, 0.10, 0.34], tile);
    }
    // hanging scalloped side flaps
    for sx in [-0.60f32, 0.60] {
        for k in 0..4 {
            let z = -0.60 + k as f32 * 0.40;
            let tile = if (k + if sx > 0.0 { 1 } else { 0 }) % 2 == 0 { atlas::t::WOOL_WHITE + 1 } else { t::WOOL_WHITE };
            put(verts, indices, sx, 1.22, z, [0.04, 0.14, 0.40], tile);
        }
    }
    // lantern at the wagon front
    put(verts, indices, 0.0, 1.12, 0.91, [0.12, 0.16, 0.12], t::LANTERN);

    // ---- shafts + crossbar linking the wagon to the horse ----
    put(verts, indices, -0.30, 0.64, 1.36, [0.06, 0.06, 1.02], t::LOG_TOP);
    put(verts, indices, 0.30, 0.64, 1.36, [0.06, 0.06, 1.02], t::LOG_TOP);
    put(verts, indices, 0.0, 0.64, 1.82, [0.66, 0.06, 0.06], t::LOG_TOP);

    // ---- pack horse pulling the wagon (diagonal leg gait) ----
    let hz = 1.92f32;
    put(verts, indices, 0.0, 0.96, hz, [0.55, 0.62, 1.05], t::HORSE_SKIN);
    put(verts, indices, 0.0, 1.28, hz + 0.38, [0.26, 0.46, 0.30], t::HORSE_SKIN);
    put(verts, indices, 0.0, 1.50, hz + 0.58, [0.28, 0.30, 0.42], t::HORSE_FACE);
    put(verts, indices, -0.11, 1.70, hz + 0.44, [0.07, 0.13, 0.05], t::HORSE_SKIN);
    put(verts, indices, 0.11, 1.70, hz + 0.44, [0.07, 0.13, 0.05], t::HORSE_SKIN);
    put(verts, indices, 0.0, 1.52, hz + 0.22, [0.08, 0.10, 0.42], t::LEG_DARK);
    // tail sway
    let tail_x = (ph * 2.0).sin() * 0.08;
    put(verts, indices, tail_x, 0.94, hz - 0.56, [0.09, 0.44, 0.09], t::LEG_DARK);
    // harness strap + saddle blanket
    put(verts, indices, 0.0, 0.98, hz + 0.12, [0.58, 0.10, 0.14], t::LOG_TOP);
    put(verts, indices, 0.0, 1.30, hz + 0.02, [0.60, 0.08, 0.50], t::WOOL_WHITE + 1);
    for (lx, lz, off) in [
        (-0.18f32, 0.38f32, std::f32::consts::PI),
        (0.18, 0.38, 0.0),
        (-0.18, -0.38, 0.0),
        (0.18, -0.38, std::f32::consts::PI),
    ] {
        let s = (ph * 2.0 + off).sin();
        let lift = s.max(0.0) * 0.06;
        put(verts, indices, lx, 0.36 + lift, hz + lz + s * 0.13, [0.14, 0.72, 0.14], t::LEG_DARK);
    }

    // ---- two traders walking beside the wagon ----
    for (ti, oz) in [(-0.45f32, 1.16f32), (0.70f32, 1.12f32)] {
        let x = oz;
        let step = ph * 2.0 + ti as f32 * 1.3;
        let leg = step.sin();
        let bob = (step * 2.0).sin().abs() * 0.015;
        for (side, ph_off) in [(-1.0f32, 0.0f32), (1.0f32, std::f32::consts::PI)] {
            let ls = (step + ph_off).sin();
            let lz = oz + side * 0.11 + ls * 0.16;
            let lift = ls.max(0.0) * 0.05;
            put(verts, indices, x, 0.34 + lift, lz, [0.20, 0.68, 0.20], t::PLAYER_PANTS);
            put(verts, indices, x, 0.07 + lift, lz + 0.03, [0.22, 0.14, 0.26], t::PLAYER_SHOES);
        }
        put(verts, indices, x, 0.96 + bob, oz, [0.40, 0.58, 0.28], t::ARMOR_CLOTH);
        // arms swing opposite to the legs
        for side in [-1.0f32, 1.0f32] {
            let az = oz + side * 0.25 - leg * 0.16;
            put(verts, indices, x + side * 0.26, 1.12 + bob, az, [0.13, 0.26, 0.13], t::ARMOR_CLOTH);
            put(verts, indices, x + side * 0.26, 0.94 + bob, az, [0.11, 0.34, 0.11], t::PLAYER_SKIN);
        }
        put(verts, indices, x, 1.42 + bob, oz, [0.36, 0.36, 0.36], t::PLAYER_FACE);
        put(verts, indices, x, 1.65 + bob, oz, [0.44, 0.10, 0.44], t::WOOL_WHITE + 3);
    }
}

fn append_meteors(meteors: &[Meteor], verts: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    for (i, m) in meteors.iter().enumerate() {
        let s = 0.42 + 0.06 * ((i as f32) + m.pos.x).sin().abs();
        push_dyn_box(verts, indices, m.pos, [s, s, s], 0.7, atlas::t::LAVA);
        push_dyn_box(verts, indices, m.pos, [s * 0.55, s * 0.55, s * 0.55], 0.3, atlas::t::GOLD_BLOCK);
    }
}

fn append_thrown_items(items: &[ThrownItem], verts: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    for t in items {
        match t.kind {
            ThrownKind::Knife => {
                let yaw = t.vel.x.atan2(t.vel.z);
                push_dyn_box(verts, indices, t.pos, [0.06, 0.06, 0.42], yaw, atlas::t::STICK);
                push_dyn_box(verts, indices, t.pos, [0.09, 0.09, 0.16], yaw, atlas::t::IRON_INGOT);
            }
            ThrownKind::Axe => {
                let yaw = t.vel.x.atan2(t.vel.z);
                push_dyn_box(verts, indices, t.pos, [0.08, 0.08, 0.46], yaw, atlas::t::STICK);
                push_dyn_box(verts, indices, yaw_offset(t.pos, yaw, 0.0, 0.2, 0.08), [0.28, 0.24, 0.08], yaw, atlas::t::IRON_INGOT);
            }
            ThrownKind::Bomb => {
                let s = 0.3 + 0.05 * (t.life * 14.0).sin();
                push_dyn_box(verts, indices, t.pos, [s, s, s], t.life * 4.0, atlas::t::TNT);
            }
            ThrownKind::Smoke => {
                let s = 0.26 + 0.04 * (t.life * 14.0).sin();
                push_dyn_box(verts, indices, t.pos, [s, s, s], t.life * 4.0, atlas::t::WOOL_WHITE + 7);
            }
            ThrownKind::Trident => {
                let yaw = t.vel.x.atan2(t.vel.z);
                push_dyn_box(verts, indices, t.pos, [0.07, 0.07, 0.95], yaw, atlas::t::STICK);
                push_dyn_box(verts, indices, yaw_offset(t.pos, yaw, 0.0, 0.0, 0.5), [0.18, 0.1, 0.3], yaw, atlas::t::PRISMARINE);
            }
            ThrownKind::Boomerang => {
                let spin = if t.life < 0.9 { t.life * 18.0 } else { (1.8 - t.life) * 18.0 };
                push_dyn_box(verts, indices, t.pos, [0.5, 0.08, 0.1], spin, atlas::t::PLANKS);
                push_dyn_box(verts, indices, yaw_offset(t.pos, spin, 0.0, 0.0, 0.12), [0.1, 0.08, 0.42], spin, atlas::t::PLANKS);
            }
        }
    }
}

fn append_spell_projectiles(projs: &[SpellProjectile], verts: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    for p in projs {
        match p.spell {
            crate::magic::Spell::Fireball => {
                let s = 0.28 + 0.05 * ((p.life * 18.0).sin());
                push_dyn_box(verts, indices, p.pos, [s, s, s], p.life * 3.0, atlas::t::LAVA);
                push_dyn_box(verts, indices, p.pos, [s * 0.55, s * 0.55, s * 0.55], 0.0, atlas::t::GOLD_BLOCK);
            }
            crate::magic::Spell::IceLance => {
                let yaw = p.vel.x.atan2(p.vel.z);
                push_dyn_box(verts, indices, p.pos, [0.16, 0.16, 0.72], yaw, atlas::t::ICE);
                push_dyn_box(verts, indices, p.pos, [0.09, 0.09, 0.5], yaw, atlas::t::SEA_LANTERN);
            }
            _ => {}
        }
    }
}

fn append_boats(boats: &[Boat], verts: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    for b in boats {
        let yaw = b.yaw;
        let bob = (b.phase * 2.2).sin() * 0.03;
        let base = Vec3::new(b.pos.x, b.pos.y + bob, b.pos.z);
        push_dyn_box(verts, indices, yaw_offset(base, yaw, 0.0, 0.12, 0.0), [0.95, 0.18, 1.7], yaw, atlas::t::PLANKS);
        for ox in [-0.48f32, 0.48] {
            push_dyn_box(verts, indices, yaw_offset(base, yaw, ox, 0.27, 0.0), [0.08, 0.28, 1.7], yaw, atlas::t::PLANKS);
        }
        for oz in [-0.83f32, 0.83] {
            push_dyn_box(verts, indices, yaw_offset(base, yaw, 0.0, 0.27, oz), [0.95, 0.28, 0.08], yaw, atlas::t::PLANKS);
        }
        push_dyn_box(verts, indices, yaw_offset(base, yaw, 0.0, 0.2, 0.3), [0.7, 0.08, 0.3], yaw, atlas::t::LOG_TOP);
        push_dyn_box(verts, indices, yaw_offset(base, yaw, 0.0, 0.2, -0.35), [0.7, 0.08, 0.3], yaw, atlas::t::LOG_TOP);
        if b.sail {
            push_dyn_box(verts, indices, yaw_offset(base, yaw, 0.0, 0.9, 0.1), [0.09, 1.4, 0.09], yaw, atlas::t::LOG_SIDE);
            push_dyn_box(verts, indices, yaw_offset(base, yaw, 0.0, 1.25, 0.18), [0.04, 1.0, 0.95], yaw, atlas::t::WOOL_WHITE);
            push_dyn_box(verts, indices, yaw_offset(base, yaw, 0.0, 1.82, 0.18), [0.06, 0.16, 0.3], yaw, atlas::t::WOOL_WHITE + 1);
        }
    }
}

fn peek_slot(
    slot: &Option<ItemStack>,
) -> Option<ItemStack> {
    slot.and_then(|st| if st.count > 0 { Some(st) } else { None })
}

fn can_put_slot(slot: &Option<ItemStack>, st: ItemStack) -> bool {
    match slot {
        None => true,
        Some(cur) => {
            let max = items::item_props(st.id).max_stack;
            max > 1 && cur.id == st.id && cur.dur == st.dur && cur.ench == st.ench && cur.count < max
        }
    }
}

fn put_one_slot(slot: &mut Option<ItemStack>, st: ItemStack) {
    match slot {
        Some(cur) => {
            let max = items::item_props(st.id).max_stack;
            if cur.id == st.id && cur.dur == st.dur && cur.ench == st.ench && cur.count < max {
                cur.count = cur.count.saturating_add(1);
            } else if max <= 1 {
                // should not happen thanks to can_put_slot
            }
        }
        None => {
            *slot = Some(ItemStack { count: 1, ..st });
        }
    }
}

fn take_one_slot(slot: &mut Option<ItemStack>) -> Option<ItemStack> {
    let st = (*slot)?;
    if st.count <= 1 {
        *slot = None;
    } else if let Some(cur) = slot.as_mut() {
        cur.count -= 1;
    }
    Some(ItemStack { count: 1, ..st })
}

fn can_put_in_slots(slots: &[Option<ItemStack>], st: ItemStack) -> bool {
    let max = items::item_props(st.id).max_stack;
    slots.iter().any(|s| match s {
        None => true,
        Some(cur) => max > 1 && cur.id == st.id && cur.dur == st.dur && cur.ench == st.ench && cur.count < max,
    })
}

fn put_one_in_slots(slots: &mut [Option<ItemStack>], st: ItemStack) -> bool {
    let max = items::item_props(st.id).max_stack;
    for s in slots.iter_mut() {
        if let Some(cur) = s {
            if max > 1 && cur.id == st.id && cur.dur == st.dur && cur.ench == st.ench && cur.count < max {
                cur.count = cur.count.saturating_add(1);
                return true;
            }
        }
    }
    for s in slots.iter_mut() {
        if s.is_none() {
            *s = Some(ItemStack { count: 1, ..st });
            return true;
        }
    }
    false
}

fn take_one_from_slots(slots: &mut [Option<ItemStack>]) -> Option<ItemStack> {
    for s in slots.iter_mut() {
        if let Some(st) = *s {
            if st.count > 1 {
                if let Some(cur) = s.as_mut() {
                    cur.count -= 1;
                }
            } else {
                *s = None;
            }
            return Some(ItemStack { count: 1, ..st });
        }
    }
    None
}

fn to_net_stack(st: ItemStack) -> crate::net::NetStack {
    crate::net::NetStack { id: st.id, count: st.count, dur: st.dur, ench: st.ench }
}

fn from_net_stack(n: crate::net::NetStack) -> Option<ItemStack> {
    if n.id == 0 || n.count == 0 {
        return None;
    }
    let max_stack = items::item_props(n.id).max_stack.max(1);
    let mut st = ItemStack::new(n.id, n.count.min(max_stack));
    if st.dur > 0 && n.dur > 0 {
        st.dur = n.dur.min(st.dur);
    }
    st.ench = n.ench;
    Some(st)
}

fn chest_to_net(c: &items::ChestState) -> Vec<Option<crate::net::NetStack>> {
    c.slots.iter().map(|s| s.map(to_net_stack)).collect()
}

fn apply_net_chest(slots: &[Option<crate::net::NetStack>]) -> items::ChestState {
    let mut c = items::ChestState::default();
    for (i, s) in slots.iter().take(items::CHEST_SIZE).enumerate() {
        c.slots[i] = s.clone().and_then(from_net_stack);
    }
    c
}

fn quest_to_net(q: &crate::quests::ActiveQuest) -> crate::net::QuestNet {
    crate::net::QuestNet {
        kind: if q.kind == crate::quests::QuestKind::Hunt { 1 } else { 0 },
        target: q.target,
        need: q.need,
        progress: q.progress,
        reward_item: q.reward_item,
        reward_count: q.reward_count,
    }
}

fn quest_from_net(n: &crate::net::QuestNet) -> crate::quests::ActiveQuest {
    crate::quests::ActiveQuest {
        kind: if n.kind == 1 { crate::quests::QuestKind::Hunt } else { crate::quests::QuestKind::Collect },
        target: n.target,
        need: n.need.max(1),
        progress: n.progress,
        reward_item: n.reward_item,
        reward_count: n.reward_count.max(1),
    }
}

/// Ray vs axis-aligned box (slab test); returns the entry distance if it hits in front.
fn ray_aabb(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let mut tmin = 0.0f32;
    let mut tmax = f32::MAX;
    for axis in 0..3 {
        let (o, d, lo, hi) = match axis {
            0 => (origin.x, dir.x, min.x, max.x),
            1 => (origin.y, dir.y, min.y, max.y),
            _ => (origin.z, dir.z, min.z, max.z),
        };
        if d.abs() < 1e-6 {
            if o < lo || o > hi {
                return None;
            }
            continue;
        }
        let inv = 1.0 / d;
        let mut t1 = (lo - o) * inv;
        let mut t2 = (hi - o) * inv;
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        tmin = tmin.max(t1);
        tmax = tmax.min(t2);
        if tmin > tmax {
            return None;
        }
    }
    if tmax < 0.0 {
        None
    } else {
        Some(tmin)
    }
}

fn append_wanderers(list: &[Wanderer], verts: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    for w in list {
        let c = w.pos + Vec3::new(0.0, (w.phase * 1.8).sin() * 0.015, 0.0);
        let yaw = w.yaw;
        match w.kind {
            NpcKind::Merchant => {
                push_dyn_box(verts, indices, yaw_offset(c, yaw, -0.12, 0.42, 0.0), [0.22, 0.84, 0.24], yaw, atlas::t::PLAYER_PANTS);
                push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.12, 0.42, 0.0), [0.22, 0.84, 0.24], yaw, atlas::t::PLAYER_PANTS);
                push_dyn_box(verts, indices, yaw_offset(c, yaw, -0.12, 0.06, 0.04), [0.24, 0.14, 0.32], yaw, atlas::t::PLAYER_SHOES);
                push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.12, 0.06, 0.04), [0.24, 0.14, 0.32], yaw, atlas::t::PLAYER_SHOES);
                push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.0, 1.12, 0.0), [0.52, 0.62, 0.3], yaw, atlas::t::WOOL_WHITE + 2);
                push_dyn_box(verts, indices, yaw_offset(c, yaw, -0.37, 1.12, 0.0), [0.16, 0.6, 0.2], yaw, atlas::t::WOOL_WHITE + 2);
                push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.37, 1.12, 0.0), [0.16, 0.6, 0.2], yaw, atlas::t::WOOL_WHITE + 2);
                push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.0, 1.66, 0.0), [0.46, 0.46, 0.46], yaw, atlas::t::PLAYER_FACE);
                push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.0, 1.93, 0.0), [0.62, 0.08, 0.62], yaw, atlas::t::WOOL_WHITE + 7);
                push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.0, 2.05, 0.0), [0.36, 0.2, 0.36], yaw, atlas::t::WOOL_WHITE + 3);
                push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.0, 1.15, -0.3), [0.42, 0.52, 0.24], yaw, atlas::t::CRAFT_TOP);
            }
            NpcKind::Hermit => {
                push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.0, 0.62, 0.0), [0.56, 1.24, 0.42], yaw, atlas::t::WOOL_WHITE + 7);
                push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.0, 1.55, 0.02), [0.5, 0.5, 0.48], yaw, atlas::t::WOOL_WHITE + 7);
                push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.0, 1.55, 0.26), [0.34, 0.34, 0.06], yaw, atlas::t::PLAYER_FACE);
                push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.0, 1.2, 0.02), [0.62, 0.14, 0.48], yaw, atlas::t::WOOL_WHITE + 4);
                push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.48, 1.0, 0.18), [0.07, 0.07, 1.5], yaw, atlas::t::STICK);
                push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.48, 1.78, 0.18), [0.16, 0.16, 0.16], yaw, atlas::t::GLOW_MUSHROOM);
            }
        }
    }
}

fn append_remote_players(players: &[crate::net::NetPlayer], verts: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    for p in players {
        let c = Vec3::new(p.x, p.y, p.z);
        let yaw = p.yaw;
        // legs, torso, arms, head using the painted player-skin atlas tiles
        push_dyn_box(verts, indices, yaw_offset(c, yaw, -0.12, 0.42, 0.0), [0.22, 0.84, 0.24], yaw, atlas::t::PLAYER_PANTS);
        push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.12, 0.42, 0.0), [0.22, 0.84, 0.24], yaw, atlas::t::PLAYER_PANTS);
        push_dyn_box(verts, indices, yaw_offset(c, yaw, -0.12, 0.06, 0.04), [0.24, 0.14, 0.32], yaw, atlas::t::PLAYER_SHOES);
        push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.12, 0.06, 0.04), [0.24, 0.14, 0.32], yaw, atlas::t::PLAYER_SHOES);
        push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.0, 1.12, 0.0), [0.5, 0.62, 0.28], yaw, atlas::t::PLAYER_SHIRT);
        push_dyn_box(verts, indices, yaw_offset(c, yaw, -0.36, 1.12, 0.0), [0.16, 0.6, 0.2], yaw, atlas::t::PLAYER_SKIN);
        push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.36, 1.12, 0.0), [0.16, 0.6, 0.2], yaw, atlas::t::PLAYER_SKIN);
        push_dyn_box(verts, indices, yaw_offset(c, yaw, 0.0, 1.66, 0.0), [0.46, 0.46, 0.46], yaw, atlas::t::PLAYER_FACE);
    }
}

fn append_minecarts(carts: &[Minecart], verts: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    let tile = atlas::t::IRON_INGOT;
    for c in carts {
        let (sa, ca) = c.yaw.sin_cos();
        let center = c.pos + Vec3::new(0.0, 0.26, 0.0);
        let sz = [0.78f32, 0.42, 0.95];
        for d in 0..6 {
            let corners = CORNERS[d];
            let uv_set = if d == 2 || d == 3 { FLAT_UV } else { SIDE_UV };
            let start = verts.len() as u32;
            if start + 4 > 65000 {
                return;
            }
            for k in 0..4 {
                let cc = corners[k];
                let lx = (cc[0] as f32 - 0.5) * sz[0];
                let ly = (cc[1] as f32 - 0.5) * sz[1];
                let lz = (cc[2] as f32 - 0.5) * sz[2];
                let wx = lx * ca + lz * sa;
                let wz = -lx * sa + lz * ca;
                verts.push(Vertex {
                    pos: [center.x + wx, center.y + ly, center.z + wz],
                    uv: mesh::tile_uv(tile, uv_set[k][0], uv_set[k][1]),
                    light: FACE_SHADE[d] * 1.05,
                    wave: 0.0,
                    sky: 1.0,
                    blk: 0.0,
                });
            }
            indices.extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
        }
    }
}

/// Push one box of the player preview model (optionally rotated around X at a pivot, then yawed).
fn push_model_box(verts: &mut Vec<Vertex>, indices: &mut Vec<u32>, center: [f32; 3], size: [f32; 3], tiles: [u8; 6], rot_x: f32, pivot_y: f32, yaw: f32) {
    let (sp, cp) = rot_x.sin_cos();
    let (sy, cy) = yaw.sin_cos();
    for d in 0..6 {
        let corners = CORNERS[d];
        let uv_set = if d == 2 || d == 3 { FLAT_UV } else { SIDE_UV };
        let start = verts.len() as u32;
        for k in 0..4 {
            let c = corners[k];
            let lx = center[0] + (c[0] as f32 - 0.5) * size[0];
            let mut ly = center[1] + (c[1] as f32 - 0.5) * size[1];
            let mut lz = center[2] + (c[2] as f32 - 0.5) * size[2];
            if rot_x != 0.0 {
                let py = ly - pivot_y;
                ly = pivot_y + py * cp - lz * sp;
                lz = py * sp + lz * cp;
            }
            let wx = lx * cy + lz * sy;
            let wz = -lx * sy + lz * cy;
            verts.push(Vertex {
                pos: [wx, ly, wz],
                uv: mesh::tile_uv(tiles[d], uv_set[k][0], uv_set[k][1]),
                light: FACE_SHADE[d],
                wave: 0.0,
                sky: 1.0,
                blk: 0.0,
            });
        }
        indices.extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
    }
}

/// Steve-like blocky player model for the inventory preview. Front faces +Z. Equipped armor
/// pieces (slots: 0 helmet, 1 chestplate, 2 leggings, 3 boots) are drawn as material-tinted
/// overlay boxes on top of the base body.
fn build_player_model(
    yaw: f32,
    head_pitch: f32,
    arm_swing: f32,
    armor: &[Option<ItemStack>; 4],
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use crate::atlas::t;
    verts.clear();
    indices.clear();
    // head: face on the front, hair on the other sides, skin underneath
    let head_tiles = [t::PLAYER_HAIR, t::PLAYER_HAIR, t::PLAYER_HAIR, t::PLAYER_SKIN, t::PLAYER_FACE, t::PLAYER_HAIR];
    push_model_box(verts, indices, [0.0, 1.70, 0.0], [0.50, 0.50, 0.50], head_tiles, -head_pitch, 1.45, yaw);
    // torso
    push_model_box(verts, indices, [0.0, 1.075, 0.0], [0.50, 0.75, 0.25], [t::PLAYER_SHIRT; 6], 0.0, 0.0, yaw);
    // arms: short sleeve (shirt) + bare arm (skin), swinging from the shoulder
    for (side, swing) in [(-1.0f32, arm_swing), (1.0f32, -arm_swing)] {
        push_model_box(verts, indices, [side * 0.375, 1.325, 0.0], [0.25, 0.25, 0.25], [t::PLAYER_SHIRT; 6], swing, 1.45, yaw);
        push_model_box(verts, indices, [side * 0.375, 0.95, 0.0], [0.25, 0.50, 0.25], [t::PLAYER_SKIN; 6], swing, 1.45, yaw);
        // legs: trousers + shoes
        push_model_box(verts, indices, [side * 0.125, 0.45, 0.0], [0.25, 0.50, 0.25], [t::PLAYER_PANTS; 6], 0.0, 0.0, yaw);
        push_model_box(verts, indices, [side * 0.125, 0.10, 0.01], [0.25, 0.20, 0.27], [t::PLAYER_SHOES; 6], 0.0, 0.0, yaw);
    }
    let tile_for = |k: usize| -> Option<u8> {
        armor[k]
            .and_then(|s| items::armor_info(s.id))
            .filter(|(kind, _)| *kind as usize == k)
            .map(|(_, tier)| t::ARMOR_CLOTH + tier.min(2))
    };
    if let Some(tile) = tile_for(0) {
        push_model_box(verts, indices, [0.0, 1.82, 0.0], [0.55, 0.26, 0.55], [tile; 6], -head_pitch, 1.45, yaw);
    }
    if let Some(tile) = tile_for(1) {
        push_model_box(verts, indices, [0.0, 1.09, 0.0], [0.55, 0.66, 0.30], [tile; 6], 0.0, 0.0, yaw);
    }
    if let Some(tile) = tile_for(2) {
        for side in [-1.0f32, 1.0f32] {
            push_model_box(verts, indices, [side * 0.125, 0.47, 0.0], [0.28, 0.48, 0.28], [tile; 6], 0.0, 0.0, yaw);
        }
    }
    if let Some(tile) = tile_for(3) {
        for side in [-1.0f32, 1.0f32] {
            push_model_box(verts, indices, [side * 0.125, 0.11, 0.01], [0.28, 0.22, 0.30], [tile; 6], 0.0, 0.0, yaw);
        }
    }
}

fn load_skin() -> SkinColors {
    let mut s = SkinColors::default();
    if let Ok(text) = std::fs::read_to_string("character.txt") {
        let nums: Vec<u8> = text.split_whitespace().filter_map(|t| t.parse::<u8>().ok()).collect();
        if nums.len() >= 15 {
            s.skin = [nums[0], nums[1], nums[2]];
            s.hair = [nums[3], nums[4], nums[5]];
            s.shirt = [nums[6], nums[7], nums[8]];
            s.pants = [nums[9], nums[10], nums[11]];
            s.shoes = [nums[12], nums[13], nums[14]];
        }
    }
    s
}

fn save_skin(s: &SkinColors) {
    let c = [s.skin, s.hair, s.shirt, s.pants, s.shoes];
    let mut text = String::new();
    for (i, col) in c.iter().enumerate() {
        if i > 0 {
            text.push(' ');
        }
        text.push_str(&format!("{} {} {}", col[0], col[1], col[2]));
    }
    text.push('\n');
    let _ = std::fs::write("character.txt", text);
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Move the cursor-held stack into a UI slot: LMB takes/places/merges/swaps, RMB places one
/// item into an empty slot. No branch ever drops items.
/// Which UI slots can take part in a click-drag distribution.
fn drag_slot_allowed(slot: UiSlot, ui: InvUi) -> bool {
    match slot {
        UiSlot::InvSlot(_) => true,
        UiSlot::CraftSlot(_) => matches!(ui, InvUi::Survival { .. }),
        UiSlot::ChestSlot(_) => matches!(ui, InvUi::Chest(_)),
        UiSlot::BackpackSlot(_) => matches!(ui, InvUi::Backpack),
        _ => false,
    }
}

/// Split `total` items over slots with the given capacities:
/// right-drag places one item per slot in order, left-drag distributes evenly round-robin
/// (so 4 items over 4 slots -> 1 each, 6 over 4 -> 2,2,1,1, 3 over 4 -> 1,1,1,0).
fn allocate_drag(total: usize, caps: &[usize], one_each: bool) -> Vec<usize> {
    let mut alloc = vec![0usize; caps.len()];
    if total == 0 || caps.is_empty() {
        return alloc;
    }
    let mut left = total;
    if one_each {
        for i in 0..caps.len() {
            if left == 0 {
                break;
            }
            let put = caps[i].min(1).min(left);
            alloc[i] = put;
            left -= put;
        }
        return alloc;
    }
    let mut progress = true;
    while left > 0 && progress {
        progress = false;
        for i in 0..caps.len() {
            if left == 0 {
                break;
            }
            if alloc[i] < caps[i] {
                alloc[i] += 1;
                left -= 1;
                progress = true;
            }
        }
    }
    alloc
}

fn slot_interact(held: &mut Option<ItemStack>, slot: &mut Option<ItemStack>, right: bool) {
    match (*held, *slot) {
        (None, cur) => {
            *held = cur;
            *slot = None;
        }
        (Some(h), None) => {
            if right {
                *slot = Some(ItemStack { id: h.id, count: 1, dur: h.dur, ench: h.ench });
                let rest = h.count - 1;
                *held = if rest == 0 { None } else { Some(ItemStack { id: h.id, count: rest, dur: h.dur, ench: h.ench }) };
            } else {
                *slot = Some(h);
                *held = None;
            }
        }
        (Some(mut h), Some(mut cur)) => {
            let max = items::item_props(h.id).max_stack;
            if h.id == cur.id && h.dur == cur.dur && h.ench == cur.ench && max > 1 {
                let put = max.saturating_sub(cur.count).min(h.count);
                cur.count += put;
                h.count -= put;
                *slot = Some(cur);
                *held = if h.count == 0 { None } else { Some(h) };
            } else {
                *slot = Some(h);
                *held = Some(cur);
            }
        }
    }
}

/// Stations (chests, furnaces, crafting tables) only stand on the solid top face of a block.
/// True when the player inventory can accept the whole `stack`: matching partial stacks first,
/// then empty slots (armor/accessory/rune slots are never used by quick craft).
fn inv_has_room(inv: &items::Inventory, stack: ItemStack) -> bool {
    let max = items::item_props(stack.id).max_stack as u32;
    let mut room = 0u32;
    if max > 1 {
        for s in inv.slots.iter().flatten() {
            if s.id == stack.id && s.dur == stack.dur && (s.count as u32) < max {
                room += max - s.count as u32;
            }
        }
    }
    for s in inv.slots.iter() {
        if s.is_none() {
            room += max;
        }
    }
    room >= stack.count as u32
}

/// Shift-click quick craft: repeatedly consume one item from every filled crafting cell while
/// the grid matches a recipe and the inventory can take the result. Returns the result template
/// and the number of crafts performed (None when nothing could be crafted).
fn quick_craft_grid(
    grid: &mut [Option<ItemStack>; 9],
    dim: usize,
    inv: &mut items::Inventory,
) -> Option<(ItemStack, usize)> {
    // each craft consumes one item from every filled cell, so this bounds the iteration count
    let cap = grid.iter().flatten().map(|s| s.count as usize).min().unwrap_or(0).min(256);
    let mut crafts = 0usize;
    let mut template: Option<ItemStack> = None;
    for _ in 0..cap {
        let Some(idx) = items::match_recipe(grid, dim) else { break };
        let result = items::recipes()[idx].result;
        if !inv_has_room(inv, result) {
            break;
        }
        for cell in grid.iter_mut() {
            if let Some(s) = cell {
                s.count -= 1;
                if s.count == 0 {
                    *cell = None;
                }
            }
        }
        let leftover = inv.add(result);
        debug_assert!(leftover.is_none(), "inv_has_room guaranteed room for the craft result");
        crafts += 1;
        template = Some(result);
    }
    template.map(|r| (r, crafts))
}

fn placement_supported(block: u8, hit_id: u8, hit_normal: IVec3) -> bool {
    if !matches!(block, CHEST | BARREL | FURNACE | CRAFTING_TABLE | ANVIL) {
        return true;
    }
    let support = def(hit_id);
    hit_normal == IVec3::new(0, 1, 0) && support.opaque && support.kind == crate::block::BlockKind::Cube
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewmodel_arm_and_item_sit_in_front_of_the_camera() {
        // camera looking along -Z: right = +X, up = +Y, forward = -Z
        let eye = Vec3::new(10.0, 70.0, 5.0);
        let right = Vec3::new(1.0, 0.0, 0.0);
        let fwd = Vec3::new(0.0, 0.0, -1.0);
        let up = right.cross(fwd);
        let mut p = crate::player::Player::new(eye);
        p.inv.slots[0] = Some(ItemStack::new(crate::block::COBBLE as u16, 8));
        let mut verts = Vec::new();
        let mut idx = Vec::new();
        append_viewmodel(&p, 0.0, 0.0, 0.0, &mut verts, &mut idx, eye, right, up, fwd);
        assert!(!verts.is_empty() && !idx.is_empty(), "viewmodel emits geometry");
        assert_eq!(verts.len() % 4, 0);
        assert!(idx.len() % 6 == 0 && idx.iter().all(|&i| (i as usize) < verts.len()));
        for v in &verts {
            assert!(v.pos[0].is_finite() && v.pos[1].is_finite() && v.pos[2].is_finite());
            // in front of the eye, close to the camera, on the lower-right side of the view
            let rel = Vec3::new(v.pos[0], v.pos[1], v.pos[2]) - eye;
            assert!(rel.z < -0.2 && rel.z > -1.6, "viewmodel depth out of range: {}", rel.z);
            assert!(rel.x > -0.2 && rel.x < 1.0, "viewmodel x out of range: {}", rel.x);
            assert!(rel.y > -1.2 && rel.y < 0.4, "viewmodel y out of range: {}", rel.y);
        }
        // empty hand still shows the arm
        let empty = crate::player::Player::new(eye);
        let (mut ev, mut ei) = (Vec::new(), Vec::new());
        append_viewmodel(&empty, 0.0, 0.0, 0.0, &mut ev, &mut ei, eye, right, up, fwd);
        assert!(!ev.is_empty() && ev.len() < verts.len(), "empty hand shows arm only");
        // swing and equip change the pose
        let (mut sv, mut si) = (Vec::new(), Vec::new());
        append_viewmodel(&p, 0.0, 0.5, 0.0, &mut sv, &mut si, eye, right, up, fwd);
        assert!(sv.iter().zip(&verts).any(|(a, b)| (a.pos[1] - b.pos[1]).abs() > 0.005), "swing must move the hand");
    }

    #[test]
    fn camera_rotation_helper_matches_right_hand_rule() {
        let p = cam_rot_about(Vec3::new(0.0, 1.0, 0.0), Vec3::ZERO, std::f32::consts::FRAC_PI_2, 0.0, 0.0);
        assert!((p.z - 1.0).abs() < 1e-4 && p.y.abs() < 1e-4, "pitch +90 maps up to +z: {p:?}");
        let q = cam_rot_about(Vec3::new(1.0, 0.0, 0.0), Vec3::ZERO, 0.0, 0.0, std::f32::consts::FRAC_PI_2);
        assert!((q.y - 1.0).abs() < 1e-4 && q.x.abs() < 1e-4, "roll +90 maps right to up: {q:?}");
        let r = cam_rot_about(Vec3::new(0.0, 2.0, 1.0), Vec3::new(0.0, 1.0, 0.0), 0.0, 0.0, 0.0);
        assert_eq!(r, Vec3::new(0.0, 2.0, 1.0));
    }

    #[test]
    fn shift_click_quick_craft_makes_all_and_stops_when_full() {
        // coal above stick -> 4 torches per craft (2x2 dense grid: index = row * 2 + col)
        let mut grid: [Option<ItemStack>; 9] = Default::default();
        grid[0] = Some(ItemStack::new(items::ITEM_COAL, 2));
        grid[2] = Some(ItemStack::new(items::ITEM_STICK, 2));
        let mut inv = items::Inventory::new();
        let (res, crafts) = quick_craft_grid(&mut grid, 2, &mut inv).expect("shift craft should craft twice");
        assert_eq!(crafts, 2);
        assert_eq!(res.id, crate::block::TORCH as u16);
        assert_eq!(inv.count(crate::block::TORCH as u16), 8);
        assert!(grid.iter().all(|c| c.is_none()), "all ingredients consumed");

        // leftover partial stack: 4 torches fit into an existing 61-stack (max 64)
        let mut grid: [Option<ItemStack>; 9] = Default::default();
        grid[0] = Some(ItemStack::new(items::ITEM_COAL, 1));
        grid[2] = Some(ItemStack::new(items::ITEM_STICK, 1));
        let mut inv = items::Inventory::new();
        inv.slots[0] = Some(ItemStack::new(crate::block::TORCH as u16, 61));
        let (_, crafts) = quick_craft_grid(&mut grid, 2, &mut inv).expect("one craft into partial stack");
        assert_eq!(crafts, 1);
        assert_eq!(inv.count(crate::block::TORCH as u16), 65);
        assert_eq!(inv.slots[0].unwrap().count, 64);
        assert!(inv.slots[1].is_some(), "remainder goes to the next free slot");

        // full inventory: nothing is consumed and the grid is untouched
        let mut grid: [Option<ItemStack>; 9] = Default::default();
        grid[0] = Some(ItemStack::new(items::ITEM_COAL, 3));
        grid[2] = Some(ItemStack::new(items::ITEM_STICK, 3));
        let mut inv = items::Inventory::new();
        for slot in inv.slots.iter_mut() {
            *slot = Some(ItemStack::new(crate::block::STONE as u16, 64));
        }
        assert!(quick_craft_grid(&mut grid, 2, &mut inv).is_none());
        assert_eq!(grid[0].unwrap().count, 3);
        assert_eq!(grid[2].unwrap().count, 3);
        assert_eq!(inv.count(crate::block::TORCH as u16), 0);
    }

    #[test]
    fn hopper_slot_helpers_move_single_items() {
        let mut slots: Vec<Option<ItemStack>> = vec![None; 3];
        slots[0] = Some(ItemStack::new(items::ITEM_IRON_INGOT, 2));
        assert!(can_put_in_slots(&slots, ItemStack::new(items::ITEM_DIAMOND, 1)));
        let taken = take_one_from_slots(&mut slots).unwrap();
        assert_eq!((taken.id, taken.count), (items::ITEM_IRON_INGOT, 1));
        assert_eq!(slots[0].unwrap().count, 1);
        let taken2 = take_one_from_slots(&mut slots).unwrap();
        assert_eq!(taken2.count, 1);
        assert!(slots[0].is_none());
        let mut dst: Vec<Option<ItemStack>> = vec![None; 2];
        assert!(put_one_in_slots(&mut dst, ItemStack::new(items::ITEM_IRON_INGOT, 1)));
        assert!(put_one_in_slots(&mut dst, ItemStack::new(items::ITEM_IRON_INGOT, 1)));
        assert_eq!(dst[0].unwrap().count, 2);
        let mut slot = Some(ItemStack::new(items::ITEM_IRON_INGOT, 3));
        assert!(can_put_slot(&slot, ItemStack::new(items::ITEM_IRON_INGOT, 1)));
        put_one_slot(&mut slot, ItemStack::new(items::ITEM_IRON_INGOT, 1));
        assert_eq!(slot.unwrap().count, 4);
        let t = take_one_slot(&mut slot).unwrap();
        assert_eq!(t.count, 1);
        assert_eq!(slot.unwrap().count, 3);
    }

    #[test]
    fn net_stack_chest_and_quest_roundtrips() {
        let stack = ItemStack::new(items::ITEM_IRON_INGOT, 5);
        let net = to_net_stack(stack);
        assert_eq!(from_net_stack(net).unwrap().id, stack.id);
        assert_eq!(from_net_stack(crate::net::NetStack { id: 5, count: 5, dur: 0, ench: 0 }).unwrap().count, 5);
        assert!(from_net_stack(crate::net::NetStack { id: 0, count: 5, dur: 0, ench: 0 }).is_none());
        assert!(from_net_stack(crate::net::NetStack { id: 5, count: 0, dur: 0, ench: 0 }).is_none());
        // worn tool keeps its durability across the wire
        let mut pick = ItemStack::new(items::tool_item(2, ToolKind::Pickaxe), 1);
        pick.dur = 50;
        assert_eq!(from_net_stack(to_net_stack(pick)).unwrap().dur, 50);
        // chest slots survive a roundtrip, unknown slots stay empty
        let mut chest = items::ChestState::default();
        chest.slots[3] = Some(stack);
        chest.slots[26] = Some(ItemStack::new(items::ITEM_BREAD, 7));
        let back = apply_net_chest(&chest_to_net(&chest));
        assert_eq!(back.slots[3].unwrap().id, stack.id);
        assert_eq!(back.slots[26].unwrap().count, 7);
        assert!(back.slots[0].is_none());
        // quest state roundtrip
        let q = crate::quests::ActiveQuest {
            kind: crate::quests::QuestKind::Hunt,
            target: 3,
            need: 4,
            progress: 2,
            reward_item: 10,
            reward_count: 2,
        };
        let qn = quest_to_net(&q);
        let qb = quest_from_net(&qn);
        assert_eq!(qb.kind, q.kind);
        assert_eq!((qb.target, qb.need, qb.progress, qb.reward_item, qb.reward_count), (3, 4, 2, 10, 2));
    }

    #[test]
    fn ray_aabb_hits_remote_player_and_misses_elsewhere() {
        let min = Vec3::new(-0.3, 0.0, -0.3);
        let max = Vec3::new(0.3, 1.8, 0.3);
        let t = ray_aabb(Vec3::new(0.0, 1.0, 5.0), Vec3::new(0.0, 0.0, -1.0), min, max).expect("straight hit");
        assert!((t - 4.7).abs() < 1e-3);
        assert!(ray_aabb(Vec3::new(2.0, 1.0, 5.0), Vec3::new(0.0, 0.0, -1.0), min, max).is_none());
        assert!(ray_aabb(Vec3::new(0.0, 1.0, 5.0), Vec3::new(0.0, 0.0, 1.0), min, max).is_none());
    }

    #[test]
    fn stations_need_a_solid_top_support() {
        let up = IVec3::new(0, 1, 0);
        let side = IVec3::new(1, 0, 0);
        assert!(placement_supported(CHEST, GRASS, up));
        assert!(placement_supported(FURNACE, STONE, up));
        assert!(placement_supported(CRAFTING_TABLE, OAK_PLANKS, up));
        // no side faces, no underside, no leaves/glass/plants as support
        assert!(!placement_supported(CHEST, GRASS, side));
        assert!(!placement_supported(CHEST, GRASS, IVec3::new(0, -1, 0)));
        assert!(!placement_supported(CHEST, OAK_LEAVES, up));
        assert!(!placement_supported(FURNACE, GLASS, up));
        assert!(!placement_supported(CRAFTING_TABLE, TALL_GRASS, up));
        // ordinary building blocks are unaffected
        assert!(placement_supported(DIRT, GRASS, side));
        assert!(placement_supported(OAK_PLANKS, OAK_LOG, side));
    }

    #[test]
    fn player_model_shows_equipped_armor_boxes() {
        let mut v = Vec::new();
        let mut i = Vec::new();
        let empty: [Option<ItemStack>; 4] = [None; 4];
        build_player_model(0.0, 0.0, 0.0, &empty, &mut v, &mut i);
        let base_v = v.len();
        let base_i = i.len();
        assert_eq!(base_v, 10 * 24, "10 body boxes without armor");
        let mut armor: [Option<ItemStack>; 4] = [None; 4];
        for k in 0..4usize {
            armor[k] = Some(ItemStack::new(items::armor_item(1, k as u8), 1));
        }
        build_player_model(0.0, 0.0, 0.0, &armor, &mut v, &mut i);
        // helmet + chestplate + 2 leggings + 2 boots = 6 extra boxes
        assert_eq!(v.len(), base_v + 6 * 24);
        assert_eq!(i.len(), base_i + 6 * 36);
        // an item in the wrong slot is ignored
        armor[0] = Some(ItemStack::new(items::armor_item(1, 3), 1));
        build_player_model(0.0, 0.0, 0.0, &armor, &mut v, &mut i);
        assert_eq!(v.len(), base_v + 5 * 24);
    }

    #[test]
    fn slot_interact_never_loses_items() {
        let a = ItemStack::new(OAK_PLANKS as u16, 10);
        let mut held = None;
        let mut slot = Some(a);
        slot_interact(&mut held, &mut slot, false); // take the whole stack
        assert_eq!(held.map(|s| (s.id, s.count)), Some((OAK_PLANKS as u16, 10)));
        assert!(slot.is_none());
        // RMB places exactly one item into an empty slot
        slot_interact(&mut held, &mut slot, true);
        assert_eq!(slot.map(|s| (s.id, s.count)), Some((OAK_PLANKS as u16, 1)));
        assert_eq!(held.map(|s| s.count), Some(9));
        // LMB merges same items up to the max stack (64)
        slot = Some(ItemStack::new(OAK_PLANKS as u16, 60));
        slot_interact(&mut held, &mut slot, false);
        assert_eq!(slot.map(|s| s.count), Some(64));
        assert_eq!(held.map(|s| s.count), Some(5));
        // LMB on a different stack swaps, keeping both stacks intact
        slot = Some(ItemStack::new(COBBLE as u16, 5));
        slot_interact(&mut held, &mut slot, false);
        assert_eq!(held.map(|s| (s.id, s.count)), Some((COBBLE as u16, 5)));
        assert_eq!(slot.map(|s| (s.id, s.count)), Some((OAK_PLANKS as u16, 5)));
        // clicking an empty slot with an empty hand does nothing
        let mut h2 = None;
        let mut s2 = None;
        slot_interact(&mut h2, &mut s2, false);
        assert!(h2.is_none() && s2.is_none());
    }
}

/// Six view-frustum planes (already oriented so that a point is inside when dot >= 0).
/// Works for both perspective and orthographic matrices; wgpu clip space has z in 0..1.
fn frustum_planes(m: Mat4) -> [[f32; 4]; 6] {
    let r0 = m.row(0);
    let r1 = m.row(1);
    let r2 = m.row(2);
    let r3 = m.row(3);
    [
        (r3 + r0).to_array(),
        (r3 - r0).to_array(),
        (r3 + r1).to_array(),
        (r3 - r1).to_array(),
        r2.to_array(),
        (r3 - r2).to_array(),
    ]
}

/// AABB vs frustum test using the positive vertex per plane.
fn aabb_in_frustum(planes: &[[f32; 4]; 6], mn: [f32; 3], mx: [f32; 3]) -> bool {
    for p in planes {
        let x = if p[0] >= 0.0 { mx[0] } else { mn[0] };
        let y = if p[1] >= 0.0 { mx[1] } else { mn[1] };
        let z = if p[2] >= 0.0 { mx[2] } else { mn[2] };
        if p[0] * x + p[1] * y + p[2] * z + p[3] < 0.0 {
            return false;
        }
    }
    true
}

fn fog_color_for(sun: &Vec3, day: f32) -> [f32; 3] {
    let sunset = smoothstep(-0.25, 0.05, sun.y) * smoothstep(0.35, 0.02, sun.y);
    let hor_day = [0.50f32, 0.70, 0.94];
    let hor_night = [0.035f32, 0.045, 0.10];
    let mut c = [
        hor_night[0] + (hor_day[0] - hor_night[0]) * day,
        hor_night[1] + (hor_day[1] - hor_night[1]) * day,
        hor_night[2] + (hor_day[2] - hor_night[2]) * day,
    ];
    let warm = [0.95f32, 0.48, 0.24];
    for i in 0..3 {
        c[i] += (warm[i] - c[i]) * sunset * 0.6;
    }
    c
}
