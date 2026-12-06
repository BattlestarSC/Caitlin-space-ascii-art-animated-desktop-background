// Animated Space Background for GNOME Shell 47–50.
//
// GNOME has no layer-shell, so the wallpaper is drawn by the animated-space-background
// renderer as one undecorated xdg_toplevel per monitor (titled
// "@io.github.battlestarsc.AnimatedSpaceBackground!<connector>"). This extension:
//   1. launches the renderer through Meta.WaylandClient so it can tell the
//      renderer's windows apart from everything else;
//   2. keeps those windows minimized, sticky, at the bottom, on their monitor
//      and out of the overview, Alt+Tab and app tracking;
//   3. paints a live Clutter.Clone of the right window inside every
//      background actor (desktop, overview workspaces, lock screen).
// The renderer only redraws after frame callbacks, so when nothing shows the
// wallpaper it idles.
//
// On the GDM login screen ("gdm" session mode, enabled only by
// `animated-space-background enable --greeter` through a GDM dconf drop-in) nothing is
// started: the extension shows the still /var/lib/animated-space-background/greeter.png,
// rendered by `animated-space-background greeter enable`, behind the login dialog.

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import Gio from 'gi://Gio';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';

import {Extension, InjectionManager} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as Background from 'resource:///org/gnome/shell/ui/background.js';
import * as Workspace from 'resource:///org/gnome/shell/ui/workspace.js';
import * as WorkspaceThumbnail from 'resource:///org/gnome/shell/ui/workspaceThumbnail.js';

const TITLE_PREFIX = '@io.github.battlestarsc.AnimatedSpaceBackground!';
const GREETER_IMAGE = '/var/lib/animated-space-background/greeter.png';
const RETRY_MS = 1000;

const isRendererWindow = w => {
    try {
        return Boolean(w?.get_title?.()?.startsWith(TITLE_PREFIX));
    } catch {
        return false;
    }
};

const log = msg => console.log(`[animated-space-background] ${msg}`);

/** The renderer subprocess, restarted with backoff if it exits. */
class Renderer {
    constructor() {
        this._client = null;
        this._proc = null;
        this._stopping = false;
        this._backoff = 2;
        this._retryId = 0;
    }

    start() {
        this._stopping = false;
        // Prefer the packaged binary over whatever comes first in PATH.
        const bin = ['/usr/bin/animated-space-background', '/usr/local/bin/animated-space-background']
            .find(p => GLib.file_test(p, GLib.FileTest.IS_EXECUTABLE)) ??
            GLib.find_program_in_path('animated-space-background');
        if (!bin) {
            log('animated-space-background binary not found in PATH; install the animated-space-background package');
            return;
        }
        const argv = [bin, 'run', '--role', 'window'];
        try {
            const launcher = new Gio.SubprocessLauncher({flags: Gio.SubprocessFlags.NONE});
            if (Meta.WaylandClient.new_subprocess) {
                // GNOME 49+
                this._client = Meta.WaylandClient.new_subprocess(global.context, launcher, argv);
                this._proc = this._client.get_subprocess();
            } else {
                // GNOME 47/48
                this._client = Meta.WaylandClient.new(global.context, launcher);
                this._proc = this._client.spawnv(global.display, argv);
            }
        } catch (e) {
            log(`cannot start renderer: ${e}`);
            this._scheduleRestart();
            return;
        }
        this._proc?.wait_async(null, () => {
            this._proc = null;
            if (!this._stopping)
                this._scheduleRestart();
        });
    }

    _scheduleRestart() {
        if (this._stopping || this._retryId)
            return;
        const delay = this._backoff;
        this._backoff = Math.min(this._backoff * 2, 120);
        log(`renderer exited; restarting in ${delay} s`);
        this._retryId = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, delay, () => {
            this._retryId = 0;
            this.start();
            return GLib.SOURCE_REMOVE;
        });
    }

    owns(window) {
        try {
            return Boolean(this._client?.owns_window(window));
        } catch {
            return false;
        }
    }

    stop() {
        this._stopping = true;
        if (this._retryId) {
            GLib.source_remove(this._retryId);
            this._retryId = 0;
        }
        try {
            this._proc?.send_signal(15);
        } catch {
            // already gone
        }
        this._proc = null;
        this._client = null;
    }
}

/**
 * Login screen: the still, scaled to cover each monitor, at the bottom of
 * the lock dialog group, whose theme paints GDM's plain background.
 */
class GreeterBackground {
    constructor() {
        this._actors = [];
        this._group = Main.layoutManager.screenShieldGroup
            .get_children().find(c => c.name === 'lockDialogGroup') ?? null;
        this._monitorsId = Main.layoutManager.connect('monitors-changed', () => this._build());
        this._build();
    }

    _build() {
        this._clear();
        if (!this._group) {
            log('login screen: lockDialogGroup not found; leaving GDM unchanged');
            return;
        }
        if (!GLib.file_test(GREETER_IMAGE, GLib.FileTest.IS_REGULAR)) {
            log(`login screen: ${GREETER_IMAGE} missing; run animated-space-background enable --greeter`);
            return;
        }
        const uri = Gio.File.new_for_path(GREETER_IMAGE).get_uri();
        for (const m of Main.layoutManager.monitors) {
            const actor = new St.Widget({
                x: m.x,
                y: m.y,
                width: m.width,
                height: m.height,
                style: `background-image: url("${uri}"); background-size: cover; background-position: center;`,
            });
            this._group.insert_child_at_index(actor, 0);
            this._actors.push(actor);
        }
    }

    _clear() {
        for (const a of this._actors)
            a.destroy();
        this._actors = [];
    }

    destroy() {
        Main.layoutManager.disconnect(this._monitorsId);
        this._clear();
    }
}

/** Keeps one renderer window minimized, sticky, lowest and on its monitor. */
class ManagedWindow {
    constructor(window) {
        this.window = window;
        this.connector = window.get_title().slice(TITLE_PREFIX.length);
        this._ids = [];
        const on = (sig, fn) => this._ids.push(window.connect(sig, fn));
        on('raised', () => this.window.lower());
        on('notify::minimized', () => {
            if (!this.window.minimized)
                this.window.minimize();
        });
        on('shown', () => this.window.minimize());
        on('notify::above', () => {
            if (this.window.above)
                this.window.unmake_above();
        });
        this.place();
    }

    monitorIndex() {
        try {
            const mm = global.backend.get_monitor_manager();
            const i = mm.get_monitor_for_connector(this.connector);
            if (i >= 0)
                return i;
        } catch {
            // fall through
        }
        return this.window.get_monitor();
    }

    place() {
        const w = this.window;
        const i = this.monitorIndex();
        if (i >= 0 && i < global.display.get_n_monitors()) {
            if (w.get_monitor() !== i)
                w.move_to_monitor(i);
            const geo = global.display.get_monitor_geometry(i);
            w.move_frame(true, geo.x, geo.y);
        }
        w.stick();
        w.lower();
        w.minimize();
    }

    release() {
        for (const id of this._ids)
            this.window.disconnect(id);
        this._ids = [];
    }
}

export default class AnimatedSpaceBackgroundExtension extends Extension {
    enable() {
        if (Main.sessionMode.isGreeter) {
            this._greeter = new GreeterBackground();
            return;
        }
        this._injections = new InjectionManager();
        this._managed = new Map();
        this._overlays = new Set();
        this._allWindowActors = () => global.get_window_actors();
        this._renderer = new Renderer();

        this._hideRendererWindows();
        this._injectBackgrounds();

        this._mapId = global.window_manager.connect_after('map', (_wm, actor) => {
            this._maybeManage(actor.get_meta_window());
        });
        this._monitorsId = Main.layoutManager.connect('monitors-changed', () => {
            for (const m of this._managed.values())
                m.place();
        });
        for (const actor of this._allWindowActors())
            this._maybeManage(actor.get_meta_window());

        this._renderer.start();
        this._reloadBackgrounds();
    }

    disable() {
        if (this._greeter) {
            this._greeter.destroy();
            this._greeter = null;
            return;
        }
        // Kept enabled in the unlock-dialog session mode on purpose: the
        // wallpaper is shown behind the lock screen too.
        global.window_manager.disconnect(this._mapId);
        Main.layoutManager.disconnect(this._monitorsId);
        this._injections.clear();
        this._injections = null;
        for (const o of [...this._overlays])
            o.destroy();
        this._overlays.clear();
        for (const m of this._managed.values())
            m.release();
        this._managed.clear();
        this._renderer.stop();
        this._renderer = null;
        this._reloadBackgrounds();
    }

    _maybeManage(window) {
        if (!window || this._managed.has(window) || !isRendererWindow(window))
            return;
        if (!this._renderer.owns(window))
            return; // a window merely titled like ours is ignored
        const m = new ManagedWindow(window);
        this._managed.set(window, m);
        window.connect('unmanaged', () => {
            m.release();
            this._managed.delete(window);
        });
    }

    _rendererActorFor(monitorIndex) {
        for (const actor of this._allWindowActors()) {
            const w = actor.get_meta_window();
            const m = this._managed.get(w);
            if (m && m.monitorIndex() === monitorIndex)
                return actor;
        }
        return null;
    }

    _injectBackgrounds() {
        const ext = this;
        this._injections.overrideMethod(Background.BackgroundManager.prototype, '_createBackgroundActor',
            original => function (...args) {
                const backgroundActor = original.call(this, ...args);
                try {
                    ext._attach(backgroundActor);
                } catch (e) {
                    log(`cannot attach to background: ${e}`);
                }
                return backgroundActor;
            });
    }

    _attach(backgroundActor) {
        const overlay = new St.Widget({
            layout_manager: new Clutter.BinLayout(),
            x_expand: true,
            y_expand: true,
            width: backgroundActor.width,
            height: backgroundActor.height,
        });
        backgroundActor.layout_manager = new Clutter.BinLayout();
        backgroundActor.add_child(overlay);
        this._overlays.add(overlay);

        let retryId = 0;
        let clone = null;
        const attachClone = () => {
            const source = this._rendererActorFor(backgroundActor.monitor);
            if (!source)
                return GLib.SOURCE_CONTINUE;
            clone = new Clutter.Clone({source});
            source.connectObject('destroy', () => {
                clone?.destroy();
                clone = null;
                if (!retryId)
                    retryId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, RETRY_MS, attachClone);
            }, overlay);
            overlay.add_child(clone);
            retryId = 0;
            return GLib.SOURCE_REMOVE;
        };
        if (attachClone() === GLib.SOURCE_CONTINUE)
            retryId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, RETRY_MS, attachClone);

        overlay.connect('destroy', () => {
            if (retryId)
                GLib.source_remove(retryId);
            retryId = 0;
            this._overlays.delete(overlay);
        });
    }

    _hideRendererWindows() {
        const ext = this;
        const inj = this._injections;
        // Only windows verified with Meta.WaylandClient.owns_window() (i.e.
        // in _managed) are hidden. Matching on the title alone would let any
        // application hide its windows from Alt+Tab and the overview by
        // choosing our title.
        const isOurs = w => Boolean(w) && ext._managed.has(w);
        const override = (proto, name, make) => {
            if (proto && typeof proto[name] === 'function')
                inj.overrideMethod(proto, name, make);
            else
                log(`skipping override of missing ${name}`);
        };

        override(Shell.Global.prototype, 'get_window_actors', original => {
            ext._allWindowActors = () => original.call(global);
            return function () {
                return original.call(this).filter(a => !isOurs(a.get_meta_window()));
            };
        });
        override(Workspace.Workspace.prototype, '_isOverviewWindow', original => function (window) {
            return isOurs(window) ? false : original.call(this, window);
        });
        override(WorkspaceThumbnail.WorkspaceThumbnail.prototype, '_isOverviewWindow', original => function (window) {
            return isOurs(window) ? false : original.call(this, window);
        });
        override(Meta.Display.prototype, 'get_tab_list', original => function (type, workspace) {
            return original.call(this, type, workspace).filter(w => !isOurs(w));
        });
        override(Shell.WindowTracker.prototype, 'get_window_app', original => function (window) {
            return isOurs(window) ? null : original.call(this, window);
        });
        override(Shell.App.prototype, 'get_windows', original => function () {
            return original.call(this).filter(w => !isOurs(w));
        });
    }

    _reloadBackgrounds() {
        const laters = global.compositor.get_laters();
        laters.add(Meta.LaterType.BEFORE_REDRAW, () => {
            try {
                Main.layoutManager._updateBackgrounds();
                Main.screenShield?._dialog?._updateBackgrounds?.();
            } catch (e) {
                log(`background reload failed: ${e}`);
            }
            return GLib.SOURCE_REMOVE;
        });
    }
}
