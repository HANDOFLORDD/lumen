/* LUMENRGB 2.0 — Architectural OLED Studio Controller
   - Exact Oklab + 2D Spatial Shader preview engine matching Rust backend
   - Zero innerHTML XSS injection, zero destructive DOM rebuilds while dragging
   - Visibility-aware, IntersectionObserver-throttled live gallery animations */

(() => {
  'use strict';

  // ==================== CONSTANTS & CATALOGS ====================
  const SHADERS = [
    { id: 'nebula',        name: 'Nebula' },
    { id: 'jade_flow',     name: 'Jade Flow' },
    { id: 'ripples',       name: 'Ripples' },
    { id: 'aurora',        name: 'Aurora' },
    { id: 'storm',         name: 'Storm' },
    { id: 'visor',         name: 'Visor' },
    { id: 'liquid',        name: 'Liquid' },
    { id: 'ember',         name: 'Ember' },
    { id: 'starfield',     name: 'Starfield' },
    { id: 'prism',         name: 'Prism' },
    { id: 'multizone',     name: 'Multizone' },
    { id: 'breathe',       name: 'Breathe' },
    { id: 'meteor',        name: 'Meteor' },
    { id: 'static',        name: 'Static' },
    { id: 'audio_horizon', name: 'Audio' },
    { id: 'ambient',       name: 'Ambience' },
    { id: 'thermal',       name: 'Thermal' },
    { id: 'lights_out',    name: 'Blackout' },
  ];

  // Cinema-graded harmonious palettes (shadow -> midtone -> accent -> highlight)
  const HARMONIES = [
    { name: 'Jade Obsidian',   colors: ['#000807', '#00352F', '#00CC84', '#1A0038', '#78FFD6'] },
    { name: 'Neon Nebula',     colors: ['#120024', '#002B36', '#00BAFF', '#F500FF', '#E8F8FF'] },
    { name: 'Galaxy Ripples',  colors: ['#0C001C', '#0018E8', '#7A00F7', '#C83CB9', '#F06BFF'] },
    { name: 'Dark Magic',      colors: ['#0A0014', '#3A0073', '#9E004A', '#FF0022', '#FF6B8A'] },
    { name: 'Obsidian Ember',  colors: ['#080100', '#4A0A00', '#D92B00', '#FF7A00', '#FFD27D'] },
    { name: 'Boreal Curtain',  colors: ['#000A12', '#003844', '#00E59B', '#00A8FF', '#8B5CF6'] },
    { name: 'Sunset Drive',    colors: ['#140424', '#5E0B5C', '#E62465', '#FF7326', '#FFD166'] },
    { name: 'Warm Tungsten',   colors: ['#140800', '#5C2604', '#C96012', '#FF9E44', '#FFD8A8'] },
  ];

  const ZONE_ORDER = ['argb1', 'argb2', 'argb3', 'mobo', 'ram1', 'ram2', 'keyboard'];

  const DEFAULT_PROFILES = [
    { id: 'jade-obsidian', name: 'Jade Obsidian', subtitle: 'Deep obsidian shadows with luminous emerald & amethyst veins', category: 'curated', builtin: true, sync_keyboard_with_pc: true, pc_effect: { effect: 'jade_flow', colors: ['#000807','#00352F','#00CC84','#1A0038','#78FFD6'], brightness: 88, speed: 46, scale: 55, contrast: 68, direction: 'forward', reactivity: 60 }, keyboard_effect: { effect: 'static', colors: ['#00CC84'], brightness: 75, speed: 40, scale: 50, contrast: 50, direction: 'forward', reactivity: 50 } },
    { id: 'neon-nebula', name: 'Neon Nebula', subtitle: 'Domain-warped cosmic clouds with cyan & magenta star glints', category: 'cosmic', builtin: true, sync_keyboard_with_pc: true, pc_effect: { effect: 'nebula', colors: ['#120024','#002B36','#00BAFF','#F500FF','#E8F8FF'], brightness: 90, speed: 44, scale: 58, contrast: 72, direction: 'diagonal', reactivity: 60 }, keyboard_effect: { effect: 'static', colors: ['#00BAFF'], brightness: 75, speed: 40, scale: 50, contrast: 50, direction: 'forward', reactivity: 50 } },
    { id: 'galaxy-ripples', name: 'Galaxy Ripples', subtitle: 'Concentric deep-space interference rings in cobalt & violet', category: 'cosmic', builtin: true, sync_keyboard_with_pc: true, pc_effect: { effect: 'ripples', colors: ['#0C001C','#0018E8','#7A00F7','#C83CB9','#F06BFF'], brightness: 88, speed: 48, scale: 54, contrast: 70, direction: 'radial_out', reactivity: 60 }, keyboard_effect: { effect: 'static', colors: ['#7A00F7'], brightness: 75, speed: 40, scale: 50, contrast: 50, direction: 'forward', reactivity: 50 } },
    { id: 'dark-magic', name: 'Dark Magic', subtitle: 'Arcane ultraviolet currents pierced by crimson energy flares', category: 'curated', builtin: true, sync_keyboard_with_pc: true, pc_effect: { effect: 'nebula', colors: ['#0A0014','#3A0073','#9E004A','#FF0022','#FF6B8A'], brightness: 88, speed: 50, scale: 52, contrast: 76, direction: 'forward', reactivity: 60 }, keyboard_effect: { effect: 'static', colors: ['#FF0022'], brightness: 75, speed: 40, scale: 50, contrast: 50, direction: 'forward', reactivity: 50 } },
  ];

  // ==================== APP STATE ====================
  let state = {
    active_profile_id: 'jade-obsidian',
    lights_out: false,
    sync_keyboard_with_pc: true,
    launch_on_startup: false,
    openrgb_bridge: false,
    openrgb_status: 'Disabled',
    pawnio_status: 'Checking...',
    plugins_loaded: 0,
    led_gamma: 2.2,
    pc_effect: { ...DEFAULT_PROFILES[0].pc_effect },
    keyboard_effect: { ...DEFAULT_PROFILES[0].keyboard_effect },
    zones: {
      argb1:    { label: 'ARGB Header 1',          enabled: true, brightness: 100, led_count: 24, max_leds: 120, connected: false, detail: 'Addressable Gen2 Ch 1', x: 0.16, y: 0.44, width: 0.16, height: 0.56, angle: 90 },
      argb2:    { label: 'ARGB Header 2',          enabled: true, brightness: 100, led_count: 24, max_leds: 120, connected: false, detail: 'Addressable Gen2 Ch 2', x: 0.46, y: 0.16, width: 0.54, height: 0.14, angle: 0 },
      argb3:    { label: 'ARGB Header 3',          enabled: true, brightness: 100, led_count: 24, max_leds: 120, connected: false, detail: 'Addressable Gen2 Ch 3', x: 0.80, y: 0.44, width: 0.16, height: 0.56, angle: 90 },
      mobo:     { label: 'Motherboard & 12V RGB',  enabled: true, brightness: 100, led_count: 3,  max_leds: 12,  connected: false, detail: 'Auto-detecting USB HID', x: 0.42, y: 0.44, width: 0.16, height: 0.18, angle: 0 },
      ram1:     { label: 'RGB Memory Slot 1',      enabled: true, brightness: 100, led_count: 8,  max_leds: 16,  connected: false, detail: 'SMBus (PawnIO)', x: 0.58, y: 0.42, width: 0.04, height: 0.28, angle: 90 },
      ram2:     { label: 'RGB Memory Slot 2',      enabled: true, brightness: 100, led_count: 8,  max_leds: 16,  connected: false, detail: 'SMBus (PawnIO)', x: 0.64, y: 0.42, width: 0.04, height: 0.28, angle: 90 },
      keyboard: { label: 'Primary Keyboard',       enabled: true, brightness: 100, led_count: 85, max_leds: 120, connected: false, detail: 'Auto-detecting USB HID', x: 0.50, y: 0.84, width: 0.78, height: 0.16, angle: 0 },
    },
    universal_devices: [],
    profiles: DEFAULT_PROFILES,
    telemetry: { ram_mb: 0, gpu_temp_c: 0, audio_level: 0, fps: 60 },
  };

  let liveFrame = null;
  let lastFrameAt = 0;
  let activeView = 'scenes';
  let activeCategory = 'all';
  let searchQuery = '';
  let activeTarget = 'pc';
  let showFieldBg = true;
  let highlightedZone = null;
  let isInteracting = false;
  let interactClearTimer = null;
  let ipcEffectTimer = null;
  let ipcZoneTimers = {};
  let toastTimer = null;
  let profilesSignature = '';
  let stopsSignature = '';
  let hwSignature = '';
  let showOfflineSlots = false;

  // Visible scene cards tracked via IntersectionObserver for near-0% idle CPU
  const visibleSceneCards = new Set();
  const sceneCardEntries = new Map(); // id -> { canvas, ctx, profile, imgData, parsedPalette }

  // ==================== COLOR SCIENCE (OKLAB + LINEAR) ====================
  function sanitizeHex(hex) {
    if (typeof hex !== 'string') return '#000000';
    const clean = hex.trim().replace(/^#/, '');
    if (/^[0-9a-fA-F]{6}$/.test(clean)) return '#' + clean.toUpperCase();
    if (/^[0-9a-fA-F]{3}$/.test(clean)) {
      return '#' + clean.split('').map(c => c + c).join('').toUpperCase();
    }
    return '#000000';
  }

  function hexToRgb01(hex) {
    const h = sanitizeHex(hex);
    return [
      parseInt(h.slice(1, 3), 16) / 255,
      parseInt(h.slice(3, 5), 16) / 255,
      parseInt(h.slice(5, 7), 16) / 255,
    ];
  }

  function srgbToLinear(c) {
    return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  }

  function linearToSrgb(c) {
    const x = Math.max(0, Math.min(1, c));
    return x <= 0.0031308 ? 12.92 * x : 1.055 * Math.pow(x, 1 / 2.4) - 0.055;
  }

  function rgbToOklab(r, g, b) {
    const lr = srgbToLinear(r), lg = srgbToLinear(g), lb = srgbToLinear(b);
    const l = Math.cbrt(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb);
    const m = Math.cbrt(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb);
    const s = Math.cbrt(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb);
    return [
      0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
      1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
      0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ];
  }

  function oklabToSrgb255(L, a, b) {
    const l_ = L + 0.3963377774 * a + 0.2158037573 * b;
    const m_ = L - 0.1055613458 * a - 0.0638541728 * b;
    const s_ = L - 0.0894841775 * a - 1.2914855480 * b;
    const l = l_ * l_ * l_, m = m_ * m_ * m_, s = s_ * s_ * s_;
    const r = linearToSrgb(+4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s);
    const g = linearToSrgb(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s);
    const bl = linearToSrgb(-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s);
    return [
      Math.max(0, Math.min(255, Math.round(r * 255))),
      Math.max(0, Math.min(255, Math.round(g * 255))),
      Math.max(0, Math.min(255, Math.round(bl * 255))),
    ];
  }

  function parsePaletteOklab(colors) {
    const arr = (colors && colors.length ? colors : ['#00CC84']).map(c => {
      const [r, g, b] = hexToRgb01(c);
      return rgbToOklab(r, g, b);
    });
    return arr;
  }

  function samplePaletteOklab(pal, t, wrap = false) {
    const n = pal.length;
    if (n === 1) return pal[0];
    let u = wrap ? ((t % 1) + 1) % 1 : Math.max(0, Math.min(1, t));
    const scaled = wrap ? u * n : u * (n - 1);
    const i0 = Math.floor(scaled) % n;
    const i1 = wrap ? (i0 + 1) % n : Math.min(i0 + 1, n - 1);
    const f = scaled - Math.floor(scaled);
    // Smoothstep for silk transitions
    const s = f * f * (3 - 2 * f);
    const c0 = pal[i0], c1 = pal[i1];
    return [
      c0[0] + (c1[0] - c0[0]) * s,
      c0[1] + (c1[1] - c0[1]) * s,
      c0[2] + (c1[2] - c0[2]) * s,
    ];
  }

  // ==================== 2D SPATIAL SHADER PREVIEW ENGINE ====================
  // Mirrors Rust src/effects.rs mathematically for 1:1 visual fidelity!
  function hash2(x, y) {
    const n = Math.sin(x * 127.1 + y * 311.7) * 43758.5453123;
    return n - Math.floor(n);
  }

  function vnoise(x, y) {
    const ix = Math.floor(x), iy = Math.floor(y);
    const fx = x - ix, fy = y - iy;
    const ux = fx * fx * (3 - 2 * fx), uy = fy * fy * (3 - 2 * fy);
    const a = hash2(ix, iy), b = hash2(ix + 1, iy);
    const c = hash2(ix, iy + 1), d = hash2(ix + 1, iy + 1);
    return a + (b - a) * ux + (c - a) * uy + (a - b - c + d) * ux * uy;
  }

  function fbm(x, y) {
    let v = 0, amp = 0.54;
    for (let i = 0; i < 3; i++) {
      v += amp * vnoise(x, y);
      x = x * 2.03 + 13.7;
      y = y * 2.01 + 7.3;
      amp *= 0.5;
    }
    return v;
  }

  function transformCoords(x, y, dir) {
    if (dir === 'reverse') return [1 - x, y];
    if (dir === 'diagonal') return [(x + y) * 0.7, (y - x + 1) * 0.7];
    if (dir === 'radial_out' || dir === 'radial_in') {
      const dx = x - 0.5, dy = y - 0.5;
      const r = Math.hypot(dx, dy) * 1.42;
      const a = (Math.atan2(dy, dx) / (Math.PI * 2)) + 0.5;
      return dir === 'radial_out' ? [r, a] : [1 - r, a];
    }
    return [x, y];
  }

  function evalShader2D(cfg, pal, x, y, t) {
    const mode = cfg.effect || 'jade_flow';
    if (mode === 'lights_out') return [0, 0, 0];

    const spd = 0.15 + (cfg.speed ?? 50) / 100 * 1.65;
    const scl = 0.6 + (cfg.scale ?? 50) / 100 * 2.8;
    const contrast = (cfg.contrast ?? 65) / 100;
    const [ux, uy] = transformCoords(x, y, cfg.direction || 'forward');
    const time = t * spd;

    let sampleT = 0.5;
    let lumaBoost = 1.0;
    let glint = 0.0;

    switch (mode) {
      case 'nebula': {
        const qx = fbm(ux * scl * 1.1 + time * 0.18, uy * scl * 1.1 - time * 0.12);
        const qy = fbm(ux * scl * 1.1 - time * 0.14 + 5.2, uy * scl * 1.1 + time * 0.16 + 1.3);
        const n = fbm(ux * scl + 1.6 * qx + time * 0.08, uy * scl + 1.6 * qy - time * 0.06);
        sampleT = Math.max(0, Math.min(1, (n - 0.18) * 1.45));
        lumaBoost = 0.22 + Math.pow(sampleT, 0.9 + contrast * 1.3) * 1.15;
        // Subtle cosmic star glints
        const sx = Math.floor(x * 26), sy = Math.floor(y * 16);
        const h = hash2(sx, sy);
        if (h > 0.945) {
          const tw = Math.pow(0.5 + 0.5 * Math.sin(time * 2.8 + h * 90), 6);
          glint = tw * 0.55;
        }
        break;
      }
      case 'jade_flow': {
        const curl = Math.sin(ux * scl * 2.4 + time * 0.7 + Math.cos(uy * scl * 2.1 - time * 0.45) * 1.8);
        const w = fbm(ux * scl * 1.25 + curl * 0.45 + time * 0.22, uy * scl * 1.25 - time * 0.15);
        const vein = Math.pow(Math.max(0, 1 - Math.abs(w * 2 - 1.05)), 2.2);
        sampleT = Math.max(0, Math.min(1, w * 0.75 + vein * 0.35));
        lumaBoost = 0.14 + Math.pow(sampleT, 1.0 + contrast * 1.4) * 1.15 + vein * 0.25;
        break;
      }
      case 'ripples': {
        const c1x = 0.5 + 0.24 * Math.sin(time * 0.45);
        const c1y = 0.5 + 0.22 * Math.cos(time * 0.38);
        const c2x = 0.5 - 0.26 * Math.cos(time * 0.33);
        const c2y = 0.5 + 0.24 * Math.sin(time * 0.51);
        const d1 = Math.hypot(x - c1x, y - c1y);
        const d2 = Math.hypot(x - c2x, y - c2y);
        const freq = 5.5 * scl;
        const r1 = 0.5 + 0.5 * Math.sin(d1 * freq - time * 2.4);
        const r2 = 0.5 + 0.5 * Math.sin(d2 * freq - time * 2.0 + 1.7);
        const v = (r1 * 0.58 + r2 * 0.42);
        sampleT = Math.max(0, Math.min(1, v));
        lumaBoost = 0.16 + Math.pow(v, 1.1 + contrast * 1.4) * 1.1;
        break;
      }
      case 'aurora': {
        const wave = Math.sin(ux * scl * 2.6 + time * 0.55) * 0.22
                   + Math.sin(ux * scl * 4.7 - time * 0.85) * 0.10;
        const dist = Math.abs((uy - 0.5) - wave);
        const curtain = Math.exp(-dist * dist * (8.0 + contrast * 14.0));
        const shimmer = 0.75 + 0.25 * Math.sin(ux * 14.0 + time * 2.1 + uy * 4.0);
        sampleT = Math.max(0, Math.min(1, ux * 0.45 + curtain * 0.55 + 0.12 * Math.sin(time * 0.3)));
        lumaBoost = 0.12 + curtain * shimmer * 1.18;
        break;
      }
      case 'storm': {
        const cloud = fbm(ux * scl * 1.4 + time * 0.35, uy * scl * 1.4 - time * 0.12);
        sampleT = Math.max(0, Math.min(1, cloud * 0.85));
        const boltBucket = Math.floor(time * 1.6);
        const boltSeed = hash2(boltBucket, 3.17);
        let flash = 0;
        if (boltSeed > 0.62) {
          const phase = (time * 1.6) - boltBucket;
          const env = Math.exp(-phase * 7.5);
          const bx = hash2(boltBucket, 9.2);
          const d = Math.abs(ux - bx - Math.sin(uy * 9 + boltBucket) * 0.08);
          flash = env * Math.exp(-d * 14.0);
        }
        lumaBoost = 0.16 + Math.pow(cloud, 1.2 + contrast) * 0.95 + flash * 1.4;
        if (flash > 0.35) sampleT = Math.min(1, sampleT + flash * 0.65);
        glint = flash * 0.55;
        break;
      }
      case 'visor': {
        const scan = 0.5 + 0.46 * Math.sin(time * 1.75);
        const d = Math.abs(ux - scan);
        const beam = Math.exp(-d * d * (24 + contrast * 52));
        const trail = Math.exp(-d * 6.5) * 0.45;
        sampleT = Math.max(0, Math.min(1, 0.2 + beam * 0.8));
        lumaBoost = 0.04 + beam * 1.25 + trail * 0.5;
        glint = Math.pow(beam, 4) * 0.35;
        break;
      }
      case 'liquid': {
        const a = Math.sin(ux * scl * 2.2 + time * 0.75);
        const b = Math.cos(uy * scl * 2.2 - time * 0.6);
        const c = Math.sin((ux + uy) * scl * 1.8 + time * 0.55);
        const d = Math.cos(Math.hypot(ux - 0.5, uy - 0.5) * scl * 3.2 - time * 0.9);
        const v = 0.5 + 0.5 * ((a + b + c + d) * 0.25);
        sampleT = ((v + time * 0.06) % 1 + 1) % 1;
        lumaBoost = 0.24 + Math.pow(v, 0.8 + contrast * 1.1) * 1.05;
        break;
      }
      case 'ember': {
        const rise = fbm(ux * scl * 1.8, (1 - uy) * scl * 1.6 - time * 1.05);
        const heat = Math.max(0, Math.min(1, (1 - uy) * 0.75 + rise * 0.65 - 0.22));
        sampleT = heat;
        lumaBoost = 0.10 + Math.pow(heat, 1.1 + contrast * 1.2) * 1.25;
        break;
      }
      case 'starfield': {
        const bg = fbm(ux * 1.6 + time * 0.06, uy * 1.6) * 0.35;
        sampleT = bg;
        lumaBoost = 0.16 + bg * 0.45;
        const gx = Math.floor(x * 20), gy = Math.floor(y * 12);
        const h = hash2(gx, gy);
        if (h > 0.80) {
          const pulse = Math.pow(0.5 + 0.5 * Math.sin(time * (1.2 + h * 2.6) + h * 50), 5);
          if (pulse > 0.12) {
            sampleT = Math.min(1, 0.55 + pulse * 0.45);
            lumaBoost = Math.max(lumaBoost, 0.25 + pulse * 1.15);
            glint = pulse * 0.45;
          }
        }
        break;
      }
      case 'prism': {
        const wave = ux * 0.75 + uy * 0.35 + 0.15 * Math.sin(uy * scl * 3.0 + time * 0.8) - time * 0.28;
        const caustic = 0.5 + 0.5 * Math.sin(ux * scl * 3.5 - uy * scl * 2.5 + time * 1.1);
        sampleT = ((wave % 1) + 1) % 1;
        lumaBoost = 0.35 + Math.pow(caustic, 0.8 + contrast) * 0.85;
        break;
      }
      case 'multizone': {
        const drift = 0.06 * Math.sin(time * 0.4);
        sampleT = Math.max(0, Math.min(1, ux * 0.8 + uy * 0.2 + drift));
        lumaBoost = 0.78 + 0.22 * (1 - contrast * 0.4);
        break;
      }
      case 'breathe': {
        const phase = time * 0.65 - (ux * 0.35 + uy * 0.35);
        const br = Math.pow(0.5 + 0.5 * Math.sin(phase), 1.6 + contrast);
        sampleT = Math.max(0, Math.min(1, 0.2 + br * 0.75));
        lumaBoost = 0.14 + br * 1.02;
        break;
      }
      case 'meteor': {
        const lane = Math.floor((uy * 4.0 + 0.5) * 1.0);
        const offset = hash2(lane, 11.3);
        const head = ((time * (0.55 + offset * 0.4) + offset) % 1.35) - 0.15;
        const d = head - ux;
        const tail = (d >= 0 && d < 0.52) ? Math.exp(-d * (6.5 + contrast * 6)) : 0;
        sampleT = Math.max(0, Math.min(1, 0.15 + tail * 0.85));
        lumaBoost = 0.08 + tail * 1.25;
        glint = Math.pow(tail, 4) * 0.4;
        break;
      }
      case 'audio_horizon': {
        const level = Math.min(1, (liveFrame?.audio ?? 0.38) * (0.5 + (cfg.reactivity ?? 60) / 60));
        const synth = 0.32 + 0.28 * Math.sin(time * 3.4) * Math.sin(time * 1.7 + ux * 4.0);
        const amp = Math.max(level, synth * 0.7);
        const bar = Math.exp(-Math.abs(uy - 0.5) * (4.5 - amp * 3.2));
        sampleT = Math.max(0, Math.min(1, ux * 0.65 + bar * 0.35));
        lumaBoost = 0.14 + bar * (0.55 + amp * 0.85);
        break;
      }
      case 'ambient': {
        const w = 0.5 + 0.5 * Math.sin(ux * 3.1 + time * 0.45) * Math.cos(uy * 2.4 - time * 0.3);
        const [r, g, b] = [0.22 + 0.38 * ux, 0.26 + 0.35 * (1 - uy), 0.35 + 0.4 * w];
        return [Math.round(r * 255), Math.round(g * 255), Math.round(b * 255)];
      }
      case 'thermal': {
        const temp = liveFrame?.temp || state.telemetry?.gpu_temp_c || 46;
        const norm = Math.max(0, Math.min(1, (temp - 32) / 52));
        sampleT = Math.max(0, Math.min(1, norm + 0.08 * Math.sin(ux * 4 + time * 1.1)));
        lumaBoost = 0.72 + 0.28 * (0.5 + 0.5 * Math.sin(time * 1.4 - uy * 2));
        break;
      }
      case 'static':
      default: {
        sampleT = pal.length > 1 ? Math.max(0, Math.min(1, ux * 0.85 + uy * 0.15)) : 0;
        lumaBoost = 0.96;
        break;
      }
    }

    const wrap = (mode === 'prism' || mode === 'liquid');
    const lab = samplePaletteOklab(pal, sampleT, wrap);
    const bright = (cfg.brightness ?? 85) / 100;
    const L = Math.max(0, Math.min(1, lab[0] * lumaBoost * (0.35 + 0.65 * bright) + glint));
    const chromaScale = Math.max(0.25, Math.min(1.15, lumaBoost * (1 - glint * 0.6)));
    return oklabToSrgb255(L, lab[1] * chromaScale, lab[2] * chromaScale);
  }

  // ==================== IPC HELPERS ====================
  function postIpc(payload) {
    try {
      if (window.ipc && typeof window.ipc.postMessage === 'function') {
        window.ipc.postMessage(JSON.stringify(payload));
      }
    } catch (_) {}
  }

  function markInteracting() {
    isInteracting = true;
    clearTimeout(interactClearTimer);
    interactClearTimer = setTimeout(() => { isInteracting = false; }, 380);
  }

  function activeEffectConfig() {
    if (!state.sync_keyboard_with_pc && activeTarget === 'keyboard') {
      return state.keyboard_effect;
    }
    return state.pc_effect;
  }

  function sendActiveEffectDebounced(immediate = false) {
    const target = state.sync_keyboard_with_pc ? 'pc' : activeTarget;
    const cfg = activeEffectConfig();
    const fire = () => {
      postIpc({ type: 'set_effect', target, config: cfg });
    };
    clearTimeout(ipcEffectTimer);
    if (immediate) {
      fire();
    } else {
      ipcEffectTimer = setTimeout(fire, 24);
    }
  }

  function sendZoneDebounced(zoneKey, patch, immediate = false) {
    clearTimeout(ipcZoneTimers[zoneKey]);
    const fire = () => postIpc({ type: 'set_zone', zone: zoneKey, ...patch });
    if (immediate) fire();
    else ipcZoneTimers[zoneKey] = setTimeout(fire, 28);
  }

  function showToast(msg) {
    const el = document.getElementById('toast');
    if (!el) return;
    el.textContent = msg;
    el.classList.add('is-visible');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => el.classList.remove('is-visible'), 2000);
  }

  // ==================== NAVIGATION & WINDOW ====================
  function setView(viewName) {
    activeView = viewName;
    document.querySelectorAll('.nav-tab').forEach(btn => {
      const on = btn.dataset.view === viewName;
      btn.classList.toggle('is-active', on);
      btn.setAttribute('aria-selected', on ? 'true' : 'false');
    });
    document.querySelectorAll('.view').forEach(sec => {
      sec.classList.toggle('is-active', sec.dataset.viewPanel === viewName);
    });
    if (viewName === 'studio') {
      resizeRigCanvas();
    }
  }

  function setupTopbar() {
    const topbar = document.getElementById('topbar');
    topbar.addEventListener('mousedown', (e) => {
      if (e.button !== 0) return;
      if (e.target.closest('button, input, label, .nav-rail')) return;
      e.preventDefault();
      postIpc({ type: 'window_action', action: 'drag' });
    });

    document.querySelectorAll('.nav-tab').forEach(btn => {
      btn.addEventListener('click', () => setView(btn.dataset.view));
    });

    document.getElementById('btn-min').addEventListener('click', () => {
      postIpc({ type: 'window_action', action: 'minimize' });
    });
    document.getElementById('btn-max').addEventListener('click', () => {
      postIpc({ type: 'window_action', action: 'maximize' });
    });
    document.getElementById('btn-close').addEventListener('click', () => {
      postIpc({ type: 'window_action', action: 'close_to_tray' });
    });

    document.getElementById('btn-blackout').addEventListener('click', () => {
      postIpc({ type: 'toggle_lights_out' });
    });
  }

  // ==================== SCENES GALLERY ====================
  const cardObserver = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      const id = entry.target.dataset.sceneId;
      if (!id) continue;
      if (entry.isIntersecting) visibleSceneCards.add(id);
      else visibleSceneCards.delete(id);
    }
  }, { root: document.getElementById('scenes-grid'), rootMargin: '60px' });

  function getFilteredProfiles() {
    const q = searchQuery.trim().toLowerCase();
    return (state.profiles || []).filter(p => {
      const cat = p.builtin ? (p.category || 'curated') : 'saved';
      if (activeCategory !== 'all' && cat !== activeCategory) return false;
      if (q) {
        const hay = `${p.name || ''} ${p.subtitle || ''} ${p.pc_effect?.effect || ''}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
  }

  function rebuildScenesGrid() {
    const grid = document.getElementById('scenes-grid');
    if (!grid) return;

    // Clean up old observer registrations
    cardObserver.disconnect();
    visibleSceneCards.clear();
    sceneCardEntries.clear();
    grid.textContent = '';

    const list = getFilteredProfiles();
    if (!list.length) {
      const empty = document.createElement('div');
      empty.style.cssText = 'grid-column:1/-1;padding:48px 0;text-align:center;color:#525252;font-family:var(--font-mono);font-size:11px;letter-spacing:0.12em;';
      empty.textContent = activeCategory === 'saved'
        ? 'NO SAVED SCENES YET — CREATE ONE IN STUDIO'
        : 'NO MATCHING SCENES';
      grid.appendChild(empty);
      return;
    }

    const frag = document.createDocumentFragment();
    for (const p of list) {
      const card = document.createElement('article');
      card.className = 'scene-card' + (!state.lights_out && state.active_profile_id === p.id ? ' is-active' : '');
      card.dataset.sceneId = p.id;

      const previewBox = document.createElement('div');
      previewBox.className = 'scene-preview-box';

      const canvas = document.createElement('canvas');
      canvas.className = 'scene-canvas';
      // Compact internal buffer (64x36) scaled smoothly by GPU -> crisp soft optical diffusion & near-zero CPU!
      canvas.width = 64;
      canvas.height = 36;
      const ctx = canvas.getContext('2d', { alpha: false });
      const imgData = ctx.createImageData(64, 36);
      previewBox.appendChild(canvas);

      const badge = document.createElement('span');
      badge.className = 'scene-active-badge';
      badge.textContent = 'ACTIVE';
      previewBox.appendChild(badge);

      if (!p.builtin) {
        const del = document.createElement('button');
        del.className = 'scene-del-btn';
        del.title = 'Delete Saved Scene';
        del.textContent = '×';
        del.addEventListener('click', (e) => {
          e.stopPropagation();
          postIpc({ type: 'delete_profile', id: p.id });
          showToast('SCENE DELETED');
        });
        previewBox.appendChild(del);
      }

      const foot = document.createElement('div');
      foot.className = 'scene-foot';

      const topRow = document.createElement('div');
      topRow.className = 'scene-row-top';

      const title = document.createElement('span');
      title.className = 'scene-name';
      title.textContent = p.name || 'Untitled Scene';

      const swatches = document.createElement('div');
      swatches.className = 'scene-swatches';
      const cols = (p.pc_effect && p.pc_effect.colors) || ['#FFFFFF'];
      cols.slice(0, 5).forEach(hex => {
        const pip = document.createElement('span');
        pip.className = 'swatch-pip';
        pip.style.background = sanitizeHex(hex);
        swatches.appendChild(pip);
      });

      topRow.appendChild(title);
      topRow.appendChild(swatches);

      const desc = document.createElement('span');
      desc.className = 'scene-desc';
      desc.textContent = p.subtitle || (p.pc_effect?.effect || '').replace('_', ' ');

      foot.appendChild(topRow);
      foot.appendChild(desc);

      card.appendChild(previewBox);
      card.appendChild(foot);

      card.addEventListener('click', () => {
        state.active_profile_id = p.id;
        state.lights_out = false;
        updateActiveSceneBadges();
        postIpc({ type: 'apply_profile', id: p.id });
        showToast((p.name || 'SCENE').toUpperCase());
      });

      frag.appendChild(card);
      sceneCardEntries.set(p.id, {
        canvas,
        ctx,
        imgData,
        profile: p,
        pal: parsePaletteOklab(cols),
      });
      cardObserver.observe(card);
    }

    grid.appendChild(frag);
  }

  function updateActiveSceneBadges() {
    document.querySelectorAll('.scene-card').forEach(el => {
      const on = !state.lights_out && el.dataset.sceneId === state.active_profile_id;
      el.classList.toggle('is-active', on);
    });
  }

  function updateStageBanner() {
    const activeProfile = (state.profiles || []).find(p => p.id === state.active_profile_id);
    const titleEl = document.getElementById('stage-title');
    const subEl = document.getElementById('stage-subtitle');
    const eyeEl = document.getElementById('stage-eyebrow-text');
    const dotEl = document.getElementById('stage-live-dot');

    if (state.lights_out) {
      eyeEl.textContent = 'SYSTEM BLACKOUT · 0% CPU';
      titleEl.textContent = 'Lights Out';
      subEl.textContent = 'All hardware LEDs powered down cleanly';
      dotEl.style.background = '#484848';
    } else if (activeProfile) {
      eyeEl.textContent = `ACTIVE SCENE · ${(activeProfile.pc_effect?.effect || '').replace('_', ' ').toUpperCase()}`;
      titleEl.textContent = activeProfile.name;
      subEl.textContent = activeProfile.subtitle || '2D Spatial Oklab Shader';
      dotEl.style.background = '#F2F2F2';
    } else {
      const sh = SHADERS.find(s => s.id === state.pc_effect.effect);
      eyeEl.textContent = 'CUSTOM STUDIO MIX';
      titleEl.textContent = sh ? sh.name : 'Custom Scene';
      subEl.textContent = 'Modified in Studio — save to keep permanently';
      dotEl.style.background = '#FF4D1C';
    }

    if (!isInteracting) {
      const qb = document.getElementById('quick-bright');
      const qs = document.getElementById('quick-speed');
      qb.value = state.pc_effect.brightness ?? 85;
      qs.value = state.pc_effect.speed ?? 50;
      document.getElementById('quick-bright-val').textContent = `${qb.value}%`;
      document.getElementById('quick-speed-val').textContent = `${qs.value}%`;
    }

    const kbBtn = document.getElementById('quick-kb-sync');
    kbBtn.classList.toggle('is-on', !!state.sync_keyboard_with_pc);
    document.getElementById('quick-kb-sync-label').textContent =
      state.sync_keyboard_with_pc ? 'KB SYNCED' : 'KB SPLIT';

    // Update universal connected hardware count pill on the main Scenes stage
    const hwPill = document.getElementById('stage-hw-pill');
    if (hwPill) {
      const coreCount = ZONE_ORDER.filter(k => state.zones[k]?.connected).length;
      const extraCount = (state.universal_devices || []).filter(d => d.connected).length;
      const total = coreCount + extraCount;
      hwPill.classList.toggle('has-devices', total > 0);
      hwPill.textContent = total > 0
        ? `${total} ${total === 1 ? 'DEVICE' : 'DEVICES'} SYNCED`
        : 'PREVIEW MODE · CONNECT RGB';
    }
  }

  function setupScenesControls() {
    document.querySelectorAll('.filter-pill').forEach(pill => {
      pill.addEventListener('click', () => {
        activeCategory = pill.dataset.cat;
        document.querySelectorAll('.filter-pill').forEach(x => x.classList.toggle('is-active', x === pill));
        rebuildScenesGrid();
      });
    });

    document.getElementById('scene-search').addEventListener('input', (e) => {
      searchQuery = e.target.value;
      rebuildScenesGrid();
    });

    document.getElementById('quick-bright').addEventListener('input', (e) => {
      markInteracting();
      const v = Number(e.target.value);
      state.pc_effect.brightness = v;
      document.getElementById('quick-bright-val').textContent = `${v}%`;
      sendActiveEffectDebounced();
    });

    document.getElementById('quick-speed').addEventListener('input', (e) => {
      markInteracting();
      const v = Number(e.target.value);
      state.pc_effect.speed = v;
      document.getElementById('quick-speed-val').textContent = `${v}%`;
      sendActiveEffectDebounced();
    });

    document.getElementById('quick-kb-sync').addEventListener('click', () => {
      const next = !state.sync_keyboard_with_pc;
      state.sync_keyboard_with_pc = next;
      postIpc({ type: 'set_sync_keyboard', synced: next });
      updateStageBanner();
      updateStudioControls();
      showToast(next ? 'KEYBOARD SYNCED WITH PC' : 'KEYBOARD INDEPENDENT MODE');
    });

    document.getElementById('btn-open-studio').addEventListener('click', () => setView('studio'));
    const hwPill = document.getElementById('stage-hw-pill');
    if (hwPill) hwPill.addEventListener('click', () => setView('hardware'));
  }

  // ==================== STUDIO CONSOLE ====================
  function buildStudioStatic() {
    // Shader buttons
    const sg = document.getElementById('shader-grid');
    sg.textContent = '';
    for (const sh of SHADERS) {
      const btn = document.createElement('button');
      btn.className = 'shader-btn';
      btn.dataset.shader = sh.id;
      btn.textContent = sh.name;
      btn.addEventListener('click', () => {
        const cfg = activeEffectConfig();
        cfg.effect = sh.id;
        state.active_profile_id = '';
        updateStudioControls();
        updateStageBanner();
        sendActiveEffectDebounced(true);
      });
      sg.appendChild(btn);
    }

    // Curated Harmony swatches
    const hb = document.getElementById('harmony-bar');
    hb.textContent = '';
    for (const h of HARMONIES) {
      const chip = document.createElement('button');
      chip.className = 'harmony-chip';
      chip.title = h.name;
      chip.style.background = `linear-gradient(90deg, ${h.colors.join(', ')})`;
      chip.addEventListener('click', () => {
        const cfg = activeEffectConfig();
        cfg.colors = [...h.colors];
        state.active_profile_id = '';
        stopsSignature = '';
        updatePaletteUI();
        sendActiveEffectDebounced(true);
        showToast(`PALETTE: ${h.name.toUpperCase()}`);
      });
      hb.appendChild(chip);
    }

    // Target segment
    document.querySelectorAll('.seg-btn').forEach(btn => {
      btn.addEventListener('click', () => {
        activeTarget = btn.dataset.target;
        if (activeTarget === 'keyboard' && state.sync_keyboard_with_pc) {
          state.sync_keyboard_with_pc = false;
          postIpc({ type: 'set_sync_keyboard', synced: false });
          showToast('KEYBOARD SPLIT FROM PC');
        }
        stopsSignature = '';
        updateStudioControls();
        updateStageBanner();
      });
    });

    // Sync checkbox
    document.getElementById('studio-kb-sync').addEventListener('change', (e) => {
      state.sync_keyboard_with_pc = e.target.checked;
      if (state.sync_keyboard_with_pc) activeTarget = 'pc';
      stopsSignature = '';
      postIpc({ type: 'set_sync_keyboard', synced: state.sync_keyboard_with_pc });
      updateStudioControls();
      updateStageBanner();
    });

    // Add color stop
    document.getElementById('btn-add-stop').addEventListener('click', () => {
      const cfg = activeEffectConfig();
      if (cfg.colors.length >= 5) return;
      cfg.colors.push('#FFFFFF');
      state.active_profile_id = '';
      stopsSignature = '';
      updatePaletteUI();
      sendActiveEffectDebounced(true);
    });

    // Parameter sliders
    const bindSlider = (id, key, valId) => {
      const el = document.getElementById(id);
      el.addEventListener('input', () => {
        markInteracting();
        const v = Number(el.value);
        activeEffectConfig()[key] = v;
        document.getElementById(valId).textContent = `${v}%`;
        sendActiveEffectDebounced();
      });
    };
    bindSlider('ctrl-brightness', 'brightness', 'val-brightness');
    bindSlider('ctrl-speed',      'speed',      'val-speed');
    bindSlider('ctrl-scale',      'scale',      'val-scale');
    bindSlider('ctrl-contrast',   'contrast',   'val-contrast');
    bindSlider('ctrl-reactivity', 'reactivity', 'val-reactivity');

    // Direction buttons
    document.querySelectorAll('.dir-btn').forEach(btn => {
      btn.addEventListener('click', () => {
        activeEffectConfig().direction = btn.dataset.dir;
        updateStudioControls();
        sendActiveEffectDebounced(true);
      });
    });

    // Canvas backdrop toggle
    document.getElementById('btn-field-bg').addEventListener('click', (e) => {
      showFieldBg = !showFieldBg;
      e.currentTarget.classList.toggle('is-active', showFieldBg);
    });

    // Save modal wiring
    const modal = document.getElementById('save-modal');
    const nameIn = document.getElementById('save-name');
    const subIn = document.getElementById('save-subtitle');
    const openModal = () => {
      nameIn.value = '';
      subIn.value = '';
      modal.hidden = false;
      setTimeout(() => nameIn.focus(), 20);
    };
    const closeModal = () => { modal.hidden = true; };

    document.getElementById('btn-save-scene').addEventListener('click', openModal);
    document.getElementById('modal-close').addEventListener('click', closeModal);
    document.getElementById('modal-cancel').addEventListener('click', closeModal);
    modal.addEventListener('click', (e) => { if (e.target === modal) closeModal(); });
    document.getElementById('modal-confirm').addEventListener('click', () => {
      const name = nameIn.value.trim();
      if (!name) { nameIn.focus(); return; }
      postIpc({
        type: 'save_profile',
        id: null,
        name,
        subtitle: subIn.value.trim(),
      });
      closeModal();
      showToast(`SAVED: ${name.toUpperCase()}`);
    });
  }

  function updatePaletteUI() {
    const cfg = activeEffectConfig();
    const cols = (cfg.colors && cfg.colors.length ? cfg.colors : ['#FFFFFF']).map(sanitizeHex);
    cfg.colors = cols;

    // Update ramp gradient
    const ramp = document.getElementById('palette-ramp');
    ramp.style.background = cols.length === 1
      ? cols[0]
      : `linear-gradient(90deg, ${cols.join(', ')})`;

    document.getElementById('btn-add-stop').disabled = cols.length >= 5;

    // Only rebuild stop inputs if count/target changed (NEVER destroy open color picker!)
    const sig = `${activeTarget}:${cols.length}`;
    const container = document.getElementById('palette-stops');
    if (sig !== stopsSignature) {
      stopsSignature = sig;
      container.textContent = '';
      cols.forEach((hex, idx) => {
        const chip = document.createElement('div');
        chip.className = 'stop-chip';

        const inp = document.createElement('input');
        inp.type = 'color';
        inp.className = 'stop-color-input';
        inp.value = hex;

        const hexSpan = document.createElement('span');
        hexSpan.className = 'stop-hex';
        hexSpan.textContent = hex;

        inp.addEventListener('input', () => {
          markInteracting();
          const v = sanitizeHex(inp.value);
          cfg.colors[idx] = v;
          hexSpan.textContent = v;
          state.active_profile_id = '';
          ramp.style.background = cfg.colors.length === 1
            ? cfg.colors[0]
            : `linear-gradient(90deg, ${cfg.colors.join(', ')})`;
          sendActiveEffectDebounced();
        });

        chip.appendChild(inp);
        chip.appendChild(hexSpan);

        if (cols.length > 1) {
          const del = document.createElement('button');
          del.className = 'stop-del';
          del.textContent = '×';
          del.title = 'Remove Stop';
          del.addEventListener('click', () => {
            cfg.colors.splice(idx, 1);
            state.active_profile_id = '';
            stopsSignature = '';
            updatePaletteUI();
            sendActiveEffectDebounced(true);
          });
          chip.appendChild(del);
        }
        container.appendChild(chip);
      });
    } else if (!isInteracting) {
      // Update values in place cleanly
      const inputs = container.querySelectorAll('.stop-color-input');
      const hexes = container.querySelectorAll('.stop-hex');
      cols.forEach((hex, i) => {
        if (inputs[i] && inputs[i].value.toUpperCase() !== hex) inputs[i].value = hex;
        if (hexes[i]) hexes[i].textContent = hex;
      });
    }
  }

  function updateStudioControls() {
    const syncCb = document.getElementById('studio-kb-sync');
    syncCb.checked = !!state.sync_keyboard_with_pc;

    const effTarget = state.sync_keyboard_with_pc ? 'pc' : activeTarget;
    document.querySelectorAll('.seg-btn').forEach(b => {
      b.classList.toggle('is-active', b.dataset.target === effTarget);
    });

    const kbSeg = document.getElementById('seg-kb-label');
    if (kbSeg) {
      const kbName = (state.zones?.keyboard?.label || 'KEYBOARD').trim();
      kbSeg.textContent = (kbName.length > 18 ? kbName.slice(0, 18) : kbName).toUpperCase();
    }

    document.getElementById('canvas-mode-label').textContent = state.sync_keyboard_with_pc
      ? 'PC + KEYBOARD UNIFIED'
      : `SPLIT MODE · EDITING ${effTarget.toUpperCase()}`;

    const cfg = activeEffectConfig();
    document.getElementById('active-shader-tag').textContent = (cfg.effect || '').replace('_', ' ').toUpperCase();
    document.querySelectorAll('.shader-btn').forEach(b => {
      b.classList.toggle('is-active', b.dataset.shader === cfg.effect);
    });

    if (!isInteracting) {
      const setS = (id, vid, val) => {
        const el = document.getElementById(id);
        el.value = val;
        document.getElementById(vid).textContent = `${val}%`;
      };
      setS('ctrl-brightness', 'val-brightness', cfg.brightness ?? 85);
      setS('ctrl-speed',      'val-speed',      cfg.speed ?? 50);
      setS('ctrl-scale',      'val-scale',      cfg.scale ?? 50);
      setS('ctrl-contrast',   'val-contrast',   cfg.contrast ?? 65);
      setS('ctrl-reactivity', 'val-reactivity', cfg.reactivity ?? 60);
    }

    const reactiveMode = cfg.effect === 'audio_horizon' || cfg.effect === 'ambient';
    document.getElementById('row-reactivity').style.display = reactiveMode ? 'flex' : 'none';

    const dir = cfg.direction || 'forward';
    document.getElementById('dir-readout').textContent = dir.replace('_', ' ').toUpperCase();
    document.querySelectorAll('.dir-btn').forEach(b => {
      b.classList.toggle('is-active', b.dataset.dir === dir);
    });

    document.getElementById('rig-gamma-readout').textContent =
      `GAMMA ${(state.led_gamma ?? 2.2).toFixed(1)} · OKLAB`;

    updatePaletteUI();
  }

  // ==================== HARDWARE RACK ====================
  const hwRefs = {};
  const extraStripRefs = [];

  function computeHardwareSignature() {
    const core = ZONE_ORDER.map(k => `${k}:${state.zones[k]?.connected ? 1 : 0}`).join(',');
    const extras = (state.universal_devices || []).map(d => `${d.id}:${d.connected ? 1 : 0}`).join(',');
    return `${showOfflineSlots ? 1 : 0}|${core}|${extras}`;
  }

  function buildHardwareRack() {
    const grid = document.getElementById('hw-grid');
    grid.textContent = '';
    for (const k of Object.keys(hwRefs)) delete hwRefs[k];
    extraStripRefs.length = 0;

    let renderedCount = 0;

    // 1. Core chassis & primary keyboard zones (connected first; offline only if toggled)
    for (const key of ZONE_ORDER) {
      const z = state.zones[key];
      if (!z) continue;
      if (!z.connected && !showOfflineSlots) continue;
      renderedCount++;

      const card = document.createElement('div');
      card.className = 'hw-card';
      card.dataset.zoneKey = key;

      const top = document.createElement('div');
      top.className = 'hw-card-top';

      const left = document.createElement('div');
      const nameRow = document.createElement('div');
      nameRow.className = 'hw-name-row';

      const dot = document.createElement('span');
      dot.className = 'hw-status-dot' + (z.connected ? ' is-connected' : '');

      const nameEl = document.createElement('span');
      nameEl.className = 'hw-card-name';
      nameEl.textContent = z.label || key;

      nameRow.appendChild(dot);
      nameRow.appendChild(nameEl);

      const detailEl = document.createElement('div');
      detailEl.className = 'hw-card-detail';
      detailEl.textContent = z.detail || '';

      left.appendChild(nameRow);
      left.appendChild(detailEl);

      const right = document.createElement('div');
      right.className = 'hw-card-right';

      const idBtn = document.createElement('button');
      idBtn.className = 'micro-btn';
      idBtn.textContent = 'IDENTIFY';
      idBtn.title = 'Flash only this hardware channel white for 1.5s';
      idBtn.addEventListener('click', () => {
        postIpc({ type: 'identify_zone', zone: key });
        showToast(`FLASHING ${(z.label || key).toUpperCase()}`);
      });

      const swLabel = document.createElement('label');
      swLabel.className = 'inline-switch';
      const swCb = document.createElement('input');
      swCb.type = 'checkbox';
      swCb.checked = !!z.enabled;
      const swTrack = document.createElement('span');
      swTrack.className = 'switch-track';
      swLabel.appendChild(swCb);
      swLabel.appendChild(swTrack);

      swCb.addEventListener('change', () => {
        state.zones[key].enabled = swCb.checked;
        sendZoneDebounced(key, { enabled: swCb.checked }, true);
      });

      right.appendChild(idBtn);
      right.appendChild(swLabel);
      top.appendChild(left);
      top.appendChild(right);

      const strip = document.createElement('canvas');
      strip.className = 'hw-strip-preview';
      strip.width = 120;
      strip.height = 8;

      const ctrls = document.createElement('div');
      ctrls.className = 'hw-controls-grid';

      const bWrap = document.createElement('div');
      bWrap.className = 'param-row';
      const bHead = document.createElement('div');
      bHead.className = 'param-head';
      const bLbl = document.createElement('span'); bLbl.textContent = 'Brightness';
      const bVal = document.createElement('span'); bVal.className = 'mono'; bVal.textContent = `${z.brightness}%`;
      bHead.appendChild(bLbl); bHead.appendChild(bVal);
      const bIn = document.createElement('input');
      bIn.type = 'range'; bIn.min = '0'; bIn.max = '100'; bIn.value = String(z.brightness);
      bIn.addEventListener('input', () => {
        markInteracting();
        const v = Number(bIn.value);
        state.zones[key].brightness = v;
        bVal.textContent = `${v}%`;
        sendZoneDebounced(key, { brightness: v });
      });
      bWrap.appendChild(bHead); bWrap.appendChild(bIn);

      const lWrap = document.createElement('div');
      lWrap.className = 'param-row';
      const lHead = document.createElement('div');
      lHead.className = 'param-head';
      const lLbl = document.createElement('span'); lLbl.textContent = 'LED Count';
      const lVal = document.createElement('span'); lVal.className = 'mono'; lVal.textContent = String(z.led_count);
      lHead.appendChild(lLbl); lHead.appendChild(lVal);
      const lIn = document.createElement('input');
      lIn.type = 'range'; lIn.min = '1'; lIn.max = String(z.max_leds || 120); lIn.value = String(z.led_count);
      lIn.addEventListener('input', () => {
        markInteracting();
        const v = Number(lIn.value);
        state.zones[key].led_count = v;
        lVal.textContent = String(v);
        sendZoneDebounced(key, { led_count: v });
      });
      lWrap.appendChild(lHead); lWrap.appendChild(lIn);

      ctrls.appendChild(bWrap);
      ctrls.appendChild(lWrap);

      card.appendChild(top);
      card.appendChild(strip);
      card.appendChild(ctrls);
      grid.appendChild(card);

      hwRefs[key] = { card, dot, nameEl, detailEl, swCb, bIn, bVal, lIn, lVal, strip, stripCtx: strip.getContext('2d') };
    }

    // 2. Universal Auto-Discovered Devices (LampArray, Major Brands, Plugins, OpenRGB, Extra RAM)
    for (const dev of (state.universal_devices || [])) {
      if (!dev.connected && !showOfflineSlots) continue;
      renderedCount++;

      const card = document.createElement('div');
      card.className = 'hw-card';

      const top = document.createElement('div');
      top.className = 'hw-card-top';

      const left = document.createElement('div');
      const nameRow = document.createElement('div');
      nameRow.className = 'hw-name-row';

      const dot = document.createElement('span');
      dot.className = 'hw-status-dot' + (dev.connected ? ' is-connected' : '');

      const nameEl = document.createElement('span');
      nameEl.className = 'hw-card-name';
      nameEl.textContent = dev.name || dev.id;

      const badge = document.createElement('span');
      badge.className = 'hw-vendor-badge';
      badge.textContent = dev.vendor || 'UNIVERSAL';

      nameRow.appendChild(dot);
      nameRow.appendChild(nameEl);
      nameRow.appendChild(badge);

      const detailEl = document.createElement('div');
      detailEl.className = 'hw-card-detail';
      detailEl.textContent = `${dev.detail || ''} · ${dev.led_count || 1} LEDs · ${dev.is_keyboard ? 'Keyboard channel' : 'PC Canvas'}`;

      left.appendChild(nameRow);
      left.appendChild(detailEl);

      const right = document.createElement('div');
      right.className = 'hw-card-right';

      const swLabel = document.createElement('label');
      swLabel.className = 'inline-switch';
      const swCb = document.createElement('input');
      swCb.type = 'checkbox';
      swCb.checked = dev.enabled !== false;
      const swTrack = document.createElement('span');
      swTrack.className = 'switch-track';
      swLabel.appendChild(swCb);
      swLabel.appendChild(swTrack);
      swCb.addEventListener('change', () => {
        dev.enabled = swCb.checked;
        postIpc({ type: 'toggle_extra_device', id: dev.id, enabled: swCb.checked });
        showToast(`${(dev.name || 'DEVICE').toUpperCase()} ${swCb.checked ? 'ENABLED' : 'MUTED'}`);
      });

      right.appendChild(swLabel);
      top.appendChild(left);
      top.appendChild(right);

      const strip = document.createElement('canvas');
      strip.className = 'hw-strip-preview';
      strip.width = 120;
      strip.height = 8;

      card.appendChild(top);
      card.appendChild(strip);
      grid.appendChild(card);

      extraStripRefs.push({
        zoneKey: dev.is_keyboard ? 'keyboard' : 'argb1',
        enabled: () => dev.enabled !== false,
        strip,
        stripCtx: strip.getContext('2d'),
      });
    }

    if (renderedCount === 0) {
      const empty = document.createElement('div');
      empty.className = 'hw-empty-banner';
      const t = document.createElement('div');
      t.className = 'hw-empty-title';
      t.textContent = 'No RGB Hardware Auto-Detected Yet';
      const d = document.createElement('div');
      d.className = 'hw-empty-desc';
      d.textContent = 'Close conflicting vendor RGB apps (Armoury Crate, iCUE, Synapse, SignalRGB), then click RESCAN BUS. For 300+ extra legacy/GPU devices, toggle OPENRGB BRIDGE or click EXPORT REPORT to request instant native support on GitHub.';
      empty.appendChild(t);
      empty.appendChild(d);
      grid.appendChild(empty);
    }

    hwSignature = computeHardwareSignature();
  }

  function updateHardwareRackInPlace() {
    const sig = computeHardwareSignature();
    if (sig !== hwSignature) buildHardwareRack();

    const startupCb = document.getElementById('hw-startup');
    startupCb.checked = !!state.launch_on_startup;

    const openrgbCb = document.getElementById('hw-openrgb');
    if (openrgbCb) openrgbCb.checked = !!state.openrgb_bridge;

    const pawnEl = document.getElementById('hw-pawnio-status');
    if (pawnEl) pawnEl.textContent = `SMBus: ${state.pawnio_status || 'Unavailable'}`;

    const plugEl = document.getElementById('hw-plugins-status');
    if (plugEl) plugEl.textContent = `Plugins: ${state.plugins_loaded || 0}`;

    const orgbEl = document.getElementById('hw-openrgb-status');
    if (orgbEl) orgbEl.textContent = `OpenRGB: ${state.openrgb_status || (state.openrgb_bridge ? 'Connecting...' : 'Off')}`;

    if (!isInteracting) {
      const g = Math.round((state.led_gamma ?? 2.2) * 10);
      document.getElementById('ctrl-gamma').value = String(g);
      document.getElementById('val-gamma').textContent = (g / 10).toFixed(1);
    }

    for (const key of ZONE_ORDER) {
      const z = state.zones[key];
      const r = hwRefs[key];
      if (!z || !r) continue;
      r.dot.classList.toggle('is-connected', !!z.connected);
      r.nameEl.textContent = z.label || key;
      r.detailEl.textContent = z.detail || '';
      r.card.classList.toggle('is-highlighted', highlightedZone === key);
      if (!isInteracting) {
        r.swCb.checked = !!z.enabled;
        r.bIn.value = String(z.brightness);
        r.bVal.textContent = `${z.brightness}%`;
        r.lIn.max = String(z.max_leds || 120);
        r.lIn.value = String(z.led_count);
        r.lVal.textContent = String(z.led_count);
      }
    }
  }

  function setupHardwareControls() {
    document.getElementById('hw-startup').addEventListener('change', (e) => {
      state.launch_on_startup = e.target.checked;
      postIpc({ type: 'set_startup', enabled: e.target.checked });
      showToast(e.target.checked ? 'LOGON AUTOSTART ENABLED' : 'LOGON AUTOSTART DISABLED');
    });

    document.getElementById('btn-rescan').addEventListener('click', () => {
      postIpc({ type: 'rescan_hardware' });
      showToast('RESCANNING ALL RGB BUSES...');
    });

    const expBtn = document.getElementById('btn-export-report');
    if (expBtn) {
      expBtn.addEventListener('click', () => {
        postIpc({ type: 'export_hardware_report' });
        showToast('PRIVACY-SAFE REPORT COPIED TO CLIPBOARD');
      });
    }

    const openrgbCb = document.getElementById('hw-openrgb');
    if (openrgbCb) {
      openrgbCb.addEventListener('change', (e) => {
        state.openrgb_bridge = e.target.checked;
        postIpc({ type: 'set_openrgb_bridge', enabled: e.target.checked });
        showToast(e.target.checked ? 'CONNECTING OPENRGB SDK BRIDGE...' : 'OPENRGB BRIDGE DISABLED');
      });
    }

    const offlineCb = document.getElementById('hw-show-offline');
    if (offlineCb) {
      offlineCb.addEventListener('change', (e) => {
        showOfflineSlots = e.target.checked;
        buildHardwareRack();
      });
    }

    const gSlider = document.getElementById('ctrl-gamma');
    gSlider.addEventListener('input', () => {
      markInteracting();
      const val = Number(gSlider.value) / 10;
      state.led_gamma = val;
      document.getElementById('val-gamma').textContent = val.toFixed(1);
      document.getElementById('rig-gamma-readout').textContent = `GAMMA ${val.toFixed(1)} · OKLAB`;
      postIpc({ type: 'set_gamma', gamma: val });
    });
  }

  // ==================== 2D SPATIAL RIG CANVAS ====================
  const rigCanvas = document.getElementById('rig-canvas');
  const rigCtx = rigCanvas.getContext('2d');
  const fieldOffscreen = document.createElement('canvas');
  fieldOffscreen.width = 72;
  fieldOffscreen.height = 46;
  const fieldCtx = fieldOffscreen.getContext('2d', { alpha: false });
  const fieldImg = fieldCtx.createImageData(72, 46);
  let rigHitBoxes = [];

  function resizeRigCanvas() {
    if (!rigCanvas) return;
    const rect = rigCanvas.getBoundingClientRect();
    if (rect.width < 10 || rect.height < 10) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    rigCanvas.width = Math.round(rect.width * dpr);
    rigCanvas.height = Math.round(rect.height * dpr);
    rigCtx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }

  window.addEventListener('resize', () => {
    if (activeView === 'studio') resizeRigCanvas();
  });

  rigCanvas.addEventListener('click', (e) => {
    const rect = rigCanvas.getBoundingClientRect();
    const mx = e.clientX - rect.left;
    const my = e.clientY - rect.top;
    for (const box of rigHitBoxes) {
      if (mx >= box.x && mx <= box.x + box.w && my >= box.y && my <= box.y + box.h) {
        highlightedZone = box.zone;
        setView('hardware');
        updateHardwareRackInPlace();
        showToast(`CALIBRATING ${(state.zones[box.zone]?.label || box.zone).toUpperCase()}`);
        return;
      }
    }
  });

  function sampleZoneRgb(zoneKey, normIdx, t, pcPal, kbPal) {
    if (state.lights_out) return [0, 0, 0];
    const z = state.zones[zoneKey];
    if (z && !z.enabled) return [0, 0, 0];

    // Prefer real authoritative Rust frame if fresh (<1.5s)
    if (liveFrame && (performance.now() - lastFrameAt) < 1500 && Array.isArray(liveFrame[zoneKey]) && liveFrame[zoneKey].length) {
      const arr = liveFrame[zoneKey];
      const idx = Math.min(arr.length - 1, Math.max(0, Math.floor(normIdx * arr.length)));
      return arr[idx];
    }

    // Fallback to matching 2D shader math
    const isKb = zoneKey === 'keyboard' && !state.sync_keyboard_with_pc;
    const cfg = isKb ? state.keyboard_effect : state.pc_effect;
    const pal = isKb ? kbPal : pcPal;
    const lx = Math.max(0, Math.min(1, (z?.x ?? 0.5) + (normIdx - 0.5) * (z?.width ?? 0.2)));
    const ly = Math.max(0, Math.min(1, z?.y ?? 0.5));
    return evalShader2D(cfg, pal, lx, ly, t);
  }

  function renderRigCanvas(t) {
    const w = rigCanvas.clientWidth;
    const h = rigCanvas.clientHeight;
    if (w < 20 || h < 20) return;

    const pcPal = parsePaletteOklab(state.pc_effect.colors);
    const kbPal = parsePaletteOklab(state.keyboard_effect.colors);

    rigCtx.fillStyle = '#000000';
    rigCtx.fillRect(0, 0, w, h);

    // 1. Live 2D Spatial Field Backdrop
    if (showFieldBg && !state.lights_out) {
      const data = fieldImg.data;
      for (let py = 0; py < 46; py++) {
        const ny = py / 45;
        for (let px = 0; px < 72; px++) {
          const nx = px / 71;
          const [r, g, b] = evalShader2D(state.pc_effect, pcPal, nx, ny, t);
          const o = (py * 72 + px) * 4;
          data[o] = r; data[o + 1] = g; data[o + 2] = b; data[o + 3] = 255;
        }
      }
      fieldCtx.putImageData(fieldImg, 0, 0);
      rigCtx.save();
      rigCtx.globalAlpha = 0.24;
      rigCtx.imageSmoothingEnabled = true;
      rigCtx.drawImage(fieldOffscreen, 0, 0, w, h);
      rigCtx.restore();
    }

    // 2. Subtle architectural precision grid
    rigCtx.strokeStyle = 'rgba(255,255,255,0.035)';
    rigCtx.lineWidth = 1;
    const step = 36;
    rigCtx.beginPath();
    for (let gx = step; gx < w; gx += step) { rigCtx.moveTo(gx + 0.5, 0); rigCtx.lineTo(gx + 0.5, h); }
    for (let gy = step; gy < h; gy += step) { rigCtx.moveTo(0, gy + 0.5); rigCtx.lineTo(w, gy + 0.5); }
    rigCtx.stroke();

    rigHitBoxes = [];

    // Helper: draw architectural bezel
    const drawBezel = (zoneKey, x, y, bw, bh, title) => {
      rigHitBoxes.push({ zone: zoneKey, x, y, w: bw, h: bh });
      const z = state.zones[zoneKey];
      const identifying = liveFrame && liveFrame.identifying === zoneKey;
      rigCtx.fillStyle = 'rgba(5,5,5,0.84)';
      rigCtx.fillRect(x, y, bw, bh);
      rigCtx.strokeStyle = identifying ? '#FFFFFF' : (z && z.enabled ? '#2A2A2A' : '#141414');
      rigCtx.lineWidth = identifying ? 1.5 : 1;
      rigCtx.strokeRect(x + 0.5, y + 0.5, bw - 1, bh - 1);

      rigCtx.fillStyle = identifying ? '#FFFFFF' : '#6A6A6A';
      rigCtx.font = '600 9.5px "Cascadia Mono", Consolas, monospace';
      rigCtx.fillText(title, x + 8, y + 14);
    };

    const pad = 26;
    const caseX = pad, caseY = pad;
    const caseW = w - pad * 2;
    const caseH = Math.round((h - pad * 2) * 0.67);

    // PC Chassis outline
    rigCtx.strokeStyle = '#1E1E1E';
    rigCtx.lineWidth = 1;
    rigCtx.strokeRect(caseX + 0.5, caseY + 0.5, caseW - 1, caseH - 1);

    // ARGB 1 (Left Intake Column)
    const colW = Math.min(108, Math.round(caseW * 0.19));
    drawBezel('argb1', caseX + 12, caseY + 12, colW, caseH - 24, 'ARGB 1');
    drawFanStack('argb1', caseX + 12, caseY + 26, colW, caseH - 42, 3, true, t, pcPal, kbPal);

    // ARGB 2 (Top AIO Array)
    const midX = caseX + colW + 24;
    const midW = caseW - colW * 2 - 48;
    const topH = Math.min(82, Math.round(caseH * 0.29));
    drawBezel('argb2', midX, caseY + 12, midW, topH, 'ARGB 2');
    drawFanStack('argb2', midX + 6, caseY + 24, midW - 12, topH - 16, 3, false, t, pcPal, kbPal);

    // ARGB 3 (Right/Rear Channel)
    const rightX = caseX + caseW - colW - 12;
    drawBezel('argb3', rightX, caseY + 12, colW, caseH - 24, 'ARGB 3');
    drawFanStack('argb3', rightX, caseY + 26, colW, caseH - 42, 3, true, t, pcPal, kbPal);

    // Motherboard + RAM inside middle well
    const moboY = caseY + topH + 22;
    const moboH = caseH - topH - 34;
    const moboW = Math.round(midW * 0.58);
    const moboTitle = (state.zones.mobo?.label || 'MOTHERBOARD').slice(0, 18).toUpperCase();
    drawBezel('mobo', midX, moboY, moboW, moboH, moboTitle);
    const moboCount = Math.max(1, state.zones.mobo?.led_count || 3);
    for (let i = 0; i < moboCount; i++) {
      const [r, g, b] = sampleZoneRgb('mobo', i / Math.max(1, moboCount), t, pcPal, kbPal);
      const lx = midX + 14 + (i / Math.max(1, moboCount - 1 || 1)) * (moboW - 28);
      const ly = moboY + moboH * 0.56;
      drawLedPip(lx, ly, 7, r, g, b);
    }

    // RAM 1 & RAM 2 vertical bars
    const ramAreaX = midX + moboW + 12;
    const ramAreaW = midW - moboW - 12;
    const stickW = Math.max(22, Math.floor((ramAreaW - 8) / 2));
    ['ram1', 'ram2'].forEach((rk, si) => {
      const rx = ramAreaX + si * (stickW + 8);
      drawBezel(rk, rx, moboY, stickW, moboH, si === 0 ? 'M1' : 'M2');
      const leds = state.zones[rk]?.led_count || 8;
      const barTop = moboY + 24;
      const barH = moboH - 34;
      const segH = barH / leds;
      for (let i = 0; i < leds; i++) {
        const [r, g, b] = sampleZoneRgb(rk, i / leds, t, pcPal, kbPal);
        rigCtx.fillStyle = `rgb(${r},${g},${b})`;
        rigCtx.fillRect(rx + 6, barTop + i * segH + 1, stickW - 12, Math.max(3, segH - 2));
      }
    });

    // Keyboard Deck (Bottom)
    const kbY = caseY + caseH + 16;
    const kbH = h - kbY - pad;
    const kbTitle = (state.zones.keyboard?.label || 'KEYBOARD').slice(0, 26).toUpperCase();
    drawBezel('keyboard', caseX, kbY, caseW, kbH,
      state.sync_keyboard_with_pc ? `${kbTitle} · SYNCED` : `${kbTitle} · INDEPENDENT`);
    const cols = 17, rows = 5;
    const innerX = caseX + 14, innerY = kbY + 24;
    const innerW = caseW - 28, innerH = Math.max(24, kbH - 34);
    const kw = (innerW - (cols - 1) * 3) / cols;
    const kh = (innerH - (rows - 1) * 3) / rows;
    for (let row = 0; row < rows; row++) {
      for (let col = 0; col < cols; col++) {
        const idx = row * cols + col;
        const [r, g, b] = sampleZoneRgb('keyboard', idx / (cols * rows), t, pcPal, kbPal);
        rigCtx.fillStyle = `rgb(${r},${g},${b})`;
        rigCtx.fillRect(innerX + col * (kw + 3), innerY + row * (kh + 3), kw, kh);
      }
    }
  }

  function drawLedPip(x, y, rad, r, g, b) {
    rigCtx.fillStyle = `rgb(${r},${g},${b})`;
    rigCtx.beginPath();
    rigCtx.arc(x, y, rad, 0, Math.PI * 2);
    rigCtx.fill();
  }

  function drawFanStack(zoneKey, x, y, w, h, fans, vertical, t, pcPal, kbPal) {
    const ledsPerFan = 12;
    const total = fans * ledsPerFan;
    for (let f = 0; f < fans; f++) {
      const cx = vertical ? x + w / 2 : x + (f + 0.5) * (w / fans);
      const cy = vertical ? y + (f + 0.5) * (h / fans) : y + h / 2;
      const rad = Math.max(10, Math.min(vertical ? w * 0.34 : (w / fans) * 0.36, vertical ? (h / fans) * 0.38 : h * 0.38));

      rigCtx.strokeStyle = '#1B1B1B';
      rigCtx.lineWidth = 1;
      rigCtx.beginPath();
      rigCtx.arc(cx, cy, rad + 3, 0, Math.PI * 2);
      rigCtx.stroke();

      for (let i = 0; i < ledsPerFan; i++) {
        const ang = (i / ledsPerFan) * Math.PI * 2 - Math.PI / 2;
        const norm = (f * ledsPerFan + i) / total;
        const [r, g, b] = sampleZoneRgb(zoneKey, norm, t, pcPal, kbPal);
        drawLedPip(cx + Math.cos(ang) * rad, cy + Math.sin(ang) * rad, 2.8, r, g, b);
      }
    }
  }

  // ==================== STAGE RIBBON & GALLERY ANIMATION LOOP ====================
  const stageCanvas = document.getElementById('stage-ribbon');
  const stageCtx = stageCanvas.getContext('2d', { alpha: false });
  const stageOff = document.createElement('canvas');
  stageOff.width = 96;
  stageOff.height = 18;
  const stageOffCtx = stageOff.getContext('2d', { alpha: false });
  const stageImg = stageOffCtx.createImageData(96, 18);

  function renderStageRibbon(t) {
    if (state.lights_out) {
      stageCtx.fillStyle = '#000000';
      stageCtx.fillRect(0, 0, stageCanvas.width, stageCanvas.height);
      return;
    }
    const pal = parsePaletteOklab(state.pc_effect.colors);
    const data = stageImg.data;
    for (let y = 0; y < 18; y++) {
      const ny = y / 17;
      for (let x = 0; x < 96; x++) {
        const nx = x / 95;
        const [r, g, b] = evalShader2D(state.pc_effect, pal, nx, ny, t);
        const o = (y * 96 + x) * 4;
        data[o] = r; data[o + 1] = g; data[o + 2] = b; data[o + 3] = 255;
      }
    }
    stageOffCtx.putImageData(stageImg, 0, 0);
    stageCtx.imageSmoothingEnabled = true;
    stageCtx.drawImage(stageOff, 0, 0, stageCanvas.width, stageCanvas.height);
  }

  function renderVisibleSceneCards(t) {
    for (const id of visibleSceneCards) {
      const entry = sceneCardEntries.get(id);
      if (!entry) continue;
      const cfg = entry.profile.pc_effect;
      const data = entry.imgData.data;
      for (let y = 0; y < 36; y++) {
        const ny = y / 35;
        for (let x = 0; x < 64; x++) {
          const nx = x / 63;
          const [r, g, b] = evalShader2D(cfg, entry.pal, nx, ny, t);
          const o = (y * 64 + x) * 4;
          data[o] = r; data[o + 1] = g; data[o + 2] = b; data[o + 3] = 255;
        }
      }
      entry.ctx.putImageData(entry.imgData, 0, 0);
    }
  }

  function renderHardwareStrips(t) {
    const pcPal = parsePaletteOklab(state.pc_effect.colors);
    const kbPal = parsePaletteOklab(state.keyboard_effect.colors);
    for (const key of ZONE_ORDER) {
      const ref = hwRefs[key];
      if (!ref) continue;
      const ctx = ref.stripCtx;
      const w = ref.strip.width;
      const segs = 24;
      const sw = w / segs;
      for (let i = 0; i < segs; i++) {
        const [r, g, b] = sampleZoneRgb(key, i / segs, t, pcPal, kbPal);
        ctx.fillStyle = `rgb(${r},${g},${b})`;
        ctx.fillRect(i * sw, 0, sw + 0.5, 8);
      }
    }
    for (const ref of extraStripRefs) {
      const ctx = ref.stripCtx;
      const w = ref.strip.width;
      const segs = 24;
      const sw = w / segs;
      const on = ref.enabled();
      for (let i = 0; i < segs; i++) {
        const [r, g, b] = on ? sampleZoneRgb(ref.zoneKey, i / segs, t, pcPal, kbPal) : [0, 0, 0];
        ctx.fillStyle = `rgb(${r},${g},${b})`;
        ctx.fillRect(i * sw, 0, sw + 0.5, 8);
      }
    }
  }

  let lastDrawMs = 0;
  function animationTick(now) {
    requestAnimationFrame(animationTick);
    if (document.hidden) return;
    // Throttle gallery to ~20fps, studio canvas to ~30fps for ultra-low CPU
    const interval = activeView === 'studio' ? 33 : 50;
    if (now - lastDrawMs < interval) return;
    lastDrawMs = now;
    const t = now * 0.001;

    if (activeView === 'scenes') {
      renderStageRibbon(t);
      renderVisibleSceneCards(t);
    } else if (activeView === 'studio') {
      renderRigCanvas(t);
    } else if (activeView === 'hardware') {
      renderHardwareStrips(t);
    }
  }

  // ==================== TELEMETRY & AUTHORITATIVE RUST SYNC ====================
  function updateTelemetryBar(ramMb, fps, tempC) {
    document.getElementById('stat-ram').textContent = ramMb > 0 ? `${ramMb.toFixed(1)} MB` : '-- MB';
    document.getElementById('stat-fps').textContent = state.lights_out ? '0 FPS' : `${Math.round(fps || 60)} FPS`;
    document.getElementById('stat-temp').textContent = tempC > 0 ? `${Math.round(tempC)}°C` : '--°C';

    const dot = document.getElementById('tele-dot');
    dot.classList.toggle('is-off', !!state.lights_out);

    const bBtn = document.getElementById('btn-blackout');
    bBtn.classList.toggle('is-blackout', !!state.lights_out);
    document.getElementById('blackout-label').textContent = state.lights_out ? 'DARK' : 'OFF';
  }

  function syncAllUI() {
    const newSig = (state.profiles || []).map(p => `${p.id}:${p.name}`).join('|');
    if (newSig !== profilesSignature) {
      profilesSignature = newSig;
      rebuildScenesGrid();
    } else {
      updateActiveSceneBadges();
    }
    updateStageBanner();
    updateStudioControls();
    updateHardwareRackInPlace();
    const t = state.telemetry || {};
    updateTelemetryBar(t.ram_mb || 0, t.fps || 60, t.gpu_temp_c || 0);
  }

  window.__LUMEN_STATE__ = function (incoming) {
    if (!incoming || typeof incoming !== 'object') return;
    state = {
      ...state,
      ...incoming,
      pc_effect: { ...state.pc_effect, ...(incoming.pc_effect || {}) },
      keyboard_effect: { ...state.keyboard_effect, ...(incoming.keyboard_effect || {}) },
      zones: { ...state.zones, ...(incoming.zones || {}) },
      telemetry: { ...state.telemetry, ...(incoming.telemetry || {}) },
    };
    syncAllUI();
  };

  window.__LUMEN_FRAME__ = function (frame) {
    if (!frame || typeof frame !== 'object') return;
    liveFrame = frame;
    lastFrameAt = performance.now();
    updateTelemetryBar(
      frame.ram_mb ?? state.telemetry.ram_mb ?? 0,
      frame.fps ?? state.telemetry.fps ?? 60,
      frame.temp ?? 0
    );
  };

  // ==================== BOOT ====================
  setupTopbar();
  setupScenesControls();
  buildStudioStatic();
  setupHardwareControls();
  syncAllUI();
  requestAnimationFrame(animationTick);
  postIpc({ type: 'get_state' });
})();
