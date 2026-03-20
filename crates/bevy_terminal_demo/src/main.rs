use bevy::asset::AssetPlugin;
use bevy::prelude::*;
use bevy_terminal::{
    BevyTerminalPlugin, SpawnTerminal, Terminal, TerminalConfig, TerminalExited, TerminalFocused,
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

struct ExitFade {
    timer: f32,
    duration: f32,
    entity: Entity,
}

/// When the last terminal exits, animate it shrinking away and quit.
fn exit_on_terminal_close(
    exited_query: Query<Entity, (With<Terminal>, With<TerminalExited>)>,
    mut exit_state: Local<Option<ExitFade>>,
    mut transform_query: Query<&mut Transform>,
    time: Res<Time>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    // Detect terminal exit — remove TerminalExited to prevent cleanup despawn.
    if exit_state.is_none() {
        if let Some(entity) = exited_query.iter().next() {
            commands.entity(entity).remove::<TerminalExited>();
            *exit_state = Some(ExitFade {
                timer: 0.0,
                duration: 0.5,
                entity,
            });
        }
    }

    if let Some(fade) = exit_state.as_mut() {
        fade.timer += time.delta_secs();
        let t = (fade.timer / fade.duration).clamp(0.0, 1.0);

        // Ease-out cubic: fast start, smooth end.
        let scale = 1.0 - t * t * t;

        if let Ok(mut transform) = transform_query.get_mut(fade.entity) {
            transform.scale = Vec3::splat(scale);
        }

        if t >= 1.0 {
            commands.entity(fade.entity).despawn();
            exit.write(AppExit::Success);
        }
    }
}
