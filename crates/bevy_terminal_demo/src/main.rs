use bevy::asset::AssetPlugin;
use bevy::prelude::*;
use bevy_terminal::{
    BevyTerminalPlugin, SpawnTerminal, Terminal, TerminalConfig, TerminalEvent, TerminalFocused,
};

fn main() {
    App::new()
        .add_plugins(DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "bevy-terminal demo".into(),
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                file_path: concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets").to_string(),
                ..default()
            })
        )
        .add_plugins(BevyTerminalPlugin)
        .add_systems(Startup, setup)
        .add_systems(Update, (auto_focus_terminal, exit_on_terminal_close))
        .run();
}

fn setup(mut commands: Commands, mut spawn_writer: MessageWriter<SpawnTerminal>) {
    commands.spawn(Camera2d);

    spawn_writer.write(SpawnTerminal {
        config: TerminalConfig {
            cols: 80,
            rows: 24,
            ..default()
        },
        position: Vec3::ZERO,
    });
}

/// Auto-focus the first terminal that doesn't have focus yet.
fn auto_focus_terminal(
    unfocused: Query<Entity, (With<Terminal>, Without<TerminalFocused>)>,
    focused: Query<(), With<TerminalFocused>>,
    mut commands: Commands,
) {
    if !focused.is_empty() {
        return;
    }
    if let Some(entity) = unfocused.iter().next() {
        commands.entity(entity).insert(TerminalFocused);
    }
}

/// Fade state for exit animation.
struct ExitFade {
    timer: f32,
    duration: f32,
}

/// When the last terminal exits, fade the terminal to black and quit.
fn exit_on_terminal_close(
    mut events: MessageReader<TerminalEvent>,
    terminals: Query<(), With<Terminal>>,
    mut exit_state: Local<Option<ExitFade>>,
    mut camera_query: Query<&mut Camera, With<Camera2d>>,
    time: Res<Time>,
    mut exit: MessageWriter<AppExit>,
) {
    // Check for child exit events to start fade.
    for event in events.read() {
        if matches!(event, TerminalEvent::ChildExited { .. }) {
            if terminals.iter().count() <= 1 && exit_state.is_none() {
                *exit_state = Some(ExitFade {
                    timer: 0.0,
                    duration: 0.6,
                });
            }
        }
    }

    // Animate fade to black, then exit.
    if let Some(fade) = exit_state.as_mut() {
        fade.timer += time.delta_secs();
        let t = (fade.timer / fade.duration).clamp(0.0, 1.0);
        // Ease-in-out cubic: smooth both entry and exit.
        let t_smooth = if t < 0.5 {
            4.0 * t * t * t
        } else {
            1.0 - (-2.0 * t + 2.0_f32).powi(3) / 2.0
        };

        // Fade clear color from transparent to black.
        if let Ok(mut camera) = camera_query.single_mut() {
            let fade_color = Color::srgba(0.0, 0.0, 0.0, t_smooth);
            camera.clear_color = ClearColorConfig::Custom(fade_color);
        }

        if t >= 1.0 {
            exit.write(AppExit::Success);
        }
    }
}
