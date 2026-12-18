-- Overworld's Hyprland. What belongs to one machine, such as its keyboard or monitors, goes in ~/.config/overworld/hyprland.lua, which runs last.

local home = os.getenv("HOME")
local config = os.getenv("XDG_CONFIG_HOME") or (home .. "/.config")
local shell = "qs -c overworld ipc call "

local path = os.getenv("PATH") or "/usr/local/bin:/usr/bin"
if not (":" .. path .. ":"):find(":" .. home .. "/.local/bin:", 1, true) then
    hl.env("PATH", home .. "/.local/bin:" .. path)
end

hl.on("hyprland.start", function()
    -- Starts again if it ever crashes, which also brings the lock screen back.
    hl.exec_cmd("until qs -c overworld; do sleep 1; done")
end)

hl.monitor({ output = "", mode = "preferred", position = "auto", scale = "auto" })

hl.config({
    general = {
        gaps_in          = 5,
        gaps_out         = 10,
        border_size      = 1,
        resize_on_border = true,
        layout           = "dwindle",
        col = {
            active_border   = "rgba(ffffff38)",
            inactive_border = "rgba(ffffff1a)",
        },
    },

    decoration = {
        rounding = 14,
        shadow = { enabled = true, range = 24, render_power = 3, color = "rgba(1a0a2066)" },
        blur   = { enabled = true, size = 8, passes = 3, vibrancy = 0.2 },
    },

    dwindle = { preserve_split = true },

    misc = {
        force_default_wallpaper    = 0,
        disable_hyprland_logo      = true,
        -- A shell that stops while the screen is locked can come back and unlock it.
        allow_session_lock_restore = true,
    },

    input = {
        numlock_by_default = true,
        touchpad = { natural_scroll = true },
    },

    -- X11 apps draw at the monitor's real resolution instead of being stretched (blurry) on a fractional scale.
    xwayland = { force_zero_scaling = true },

    ecosystem = { enforce_permissions = true },
})

hl.permission(".*/quickshell", "screencopy", "allow")
hl.permission(".*/grim", "screencopy", "allow")

hl.curve("settle", { type = "bezier", points = { {0.16, 1}, {0.3, 1} } })
hl.animation({ leaf = "windows",    enabled = true, speed = 3, bezier = "settle", style = "popin 92%" })
hl.animation({ leaf = "fade",       enabled = true, speed = 2, bezier = "settle" })
hl.animation({ leaf = "layers",     enabled = true, speed = 2, bezier = "settle", style = "fade" })
hl.animation({ leaf = "workspaces", enabled = true, speed = 3, bezier = "settle", style = "slide" })

hl.layer_rule({
    match        = { namespace = "^overworld:(bar|dock|panel|notices|level)$" },
    blur         = true,
    ignore_alpha = 0.3,
})

-- An app may ask to be maximized as it opens; tiling decides instead.
hl.window_rule({ name = "no-maximize", match = { class = ".*" }, suppress_event = "maximize" })

hl.window_rule({
    name  = "chat",
    match = { class = "^org.quickshell$", title = "^Chat$" },
    float = true,
    size  = "960 680",
})

hl.window_rule({
    name  = "picture-in-picture",
    match = { title = "^(Picture-in-Picture|Picture in picture)$" },
    float = true,
    pin   = true,
    keep_aspect_ratio = true,
    no_initial_focus  = true,
    size  = "480 270",
    move  = "(monitor_w-window_w-20) (monitor_h-window_h-20)",
})

local function run(keys, command, options)
    hl.bind(keys, hl.dsp.exec_cmd(command), options)
end

hl.bind("SUPER + Super_L", hl.dsp.global("overworld:search"), { release = true })
run("SUPER + SPACE", shell .. "panel toggle search")
run("SUPER + A",     shell .. "panel toggle controls")
run("SUPER + C",     shell .. "chat toggle")
run("SUPER + L",     shell .. "lock lock")
run("switch:on:Lid Switch", shell .. "lock lock", { locked = true })

run("Print",             shell .. "capture region")
run("SHIFT + Print",     shell .. "capture screen")
run("SUPER + SHIFT + S", shell .. "capture region")

run("SUPER + T", "kitty")
run("SUPER + E", "nautilus")

hl.bind("SUPER + W", hl.dsp.window.close())
hl.bind("SUPER + F", hl.dsp.window.float({ action = "toggle" }))
hl.bind("ALT + Tab", hl.dsp.window.cycle_next())

for key, direction in pairs({ Left = "l", Right = "r", Up = "u", Down = "d" }) do
    hl.bind("SUPER + " .. key,         hl.dsp.focus({ direction = direction }))
    hl.bind("SUPER + SHIFT + " .. key, hl.dsp.window.move({ direction = direction }))
end

for i = 1, 10 do
    local key = tostring(i % 10)
    hl.bind("SUPER + " .. key,         hl.dsp.focus({ workspace = tostring(i) }))
    hl.bind("SUPER + SHIFT + " .. key, hl.dsp.window.move({ workspace = tostring(i) }))
end

hl.bind("SUPER + mouse_down", hl.dsp.focus({ workspace = "e-1" }))
hl.bind("SUPER + mouse_up",   hl.dsp.focus({ workspace = "e+1" }))
hl.bind("SUPER + mouse:272",  hl.dsp.window.drag(),   { mouse = true })
hl.bind("SUPER + mouse:273",  hl.dsp.window.resize(), { mouse = true })
hl.gesture({ fingers = 3, direction = "horizontal", action = "workspace" })

local held = { locked = true, repeating = true }
run("XF86AudioRaiseVolume",  "wpctl set-volume -l 1 @DEFAULT_AUDIO_SINK@ 5%+", held)
run("XF86AudioLowerVolume",  "wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-", held)
run("XF86MonBrightnessUp",   "brightnessctl set 5%+", held)
run("XF86MonBrightnessDown", "brightnessctl set -n1 5%-", held)
run("XF86AudioMute",    "wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle", { locked = true })
run("XF86AudioMicMute", "wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle", { locked = true })
run("XF86AudioPlay",    "playerctl play-pause", { locked = true })
run("XF86AudioPrev",    "playerctl previous", { locked = true })
run("XF86AudioNext",    "playerctl next", { locked = true })

local own = config .. "/overworld/hyprland.lua"
local file = io.open(own)
if file then
    file:close()
    dofile(own)
end
