-- quasar-earth for Hyprland >= 0.55 (Lua config).
--
-- Copy to ~/.config/hypr/quasar-earth.lua (or let `quasar-earth enable` write
-- it) and load it from ~/.config/hypr/hyprland.lua with:
--
--     pcall(require, "quasar-earth")
--
-- pcall keeps the rest of hyprland.lua working even if this file is missing.

-- Start the wallpaper once per Hyprland session. (A top-level hl.exec_cmd
-- would run again on every config reload.)
hl.on("hyprland.start", function()
    hl.exec_cmd("quasar-earth run")
end)

-- The wallpaper is a background layer named "quasar-earth" and the
-- screensaver an overlay layer named "quasar-earth-screensaver"
-- (check with `hyprctl layers`). Neither needs Hyprland's open/close animation.
hl.layer_rule({
    name = "quasar-earth-wallpaper",
    match = { namespace = "^quasar-earth$" },
    no_anim = true,
})
hl.layer_rule({
    name = "quasar-earth-screensaver",
    match = { namespace = "^quasar-earth-screensaver$" },
    no_anim = true,
    no_screen_share = true,
})

-- Quasar crust behind the wallpaper instead of Hyprland's default wallpaper,
-- so nothing else flashes up before the first frame.
hl.config({
    misc = {
        disable_hyprland_logo = true,
        force_default_wallpaper = 0,
        background_color = "rgb(0F0E14)",
    },
})
