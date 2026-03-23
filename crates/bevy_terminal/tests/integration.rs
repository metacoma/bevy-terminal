use bevy::prelude::*;
use bevy_terminal::pty::TerminalInstances;
use bevy_terminal::{
    SpawnTerminal, Terminal, TerminalBackendId, TerminalCellData, TerminalCorePlugin,
    TerminalDimensions, TerminalThemeData,
};

fn build_headless_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins(TerminalCorePlugin);
    app
}

fn spawn_one(mut writer: MessageWriter<SpawnTerminal>) {
    writer.write(SpawnTerminal::default());
}

fn spawn_three(mut writer: MessageWriter<SpawnTerminal>) {
    for _ in 0..3 {
        writer.write(SpawnTerminal::default());
    }
}

#[test]
fn spawn_terminal_creates_entity_with_components() {
    let mut app = build_headless_app();
    app.add_systems(Startup, spawn_one);
    // Startup + one update to process SpawnTerminal.
    app.update();
    app.update();

    // Verify the terminal entity exists with expected components.
    let mut query = app
        .world_mut()
        .query_filtered::<Entity, With<Terminal>>();
    let entities: Vec<Entity> = query.iter(app.world()).collect();
    assert_eq!(entities.len(), 1, "expected exactly 1 terminal entity");

    // Verify it has the key data components.
    let entity = entities[0];
    let world = app.world();
    assert!(world.get::<TerminalBackendId>(entity).is_some());
    assert!(world.get::<TerminalDimensions>(entity).is_some());
    assert!(world.get::<TerminalCellData>(entity).is_some());
    assert!(world.get::<TerminalThemeData>(entity).is_some());
}

#[test]
fn backend_exists_in_resource() {
    let mut app = build_headless_app();
    app.add_systems(Startup, spawn_one);
    app.update();
    app.update();

    let mut query = app.world_mut().query::<&TerminalBackendId>();
    let backend_id = query.single(app.world()).unwrap().0;

    let instances = app.world().resource::<TerminalInstances>();
    assert!(
        instances.get(backend_id).is_some(),
        "backend should exist in TerminalInstances"
    );
}

#[test]
fn multiple_terminals_get_unique_ids() {
    let mut app = build_headless_app();
    app.add_systems(Startup, spawn_three);
    app.update();
    app.update();

    let mut query = app.world_mut().query::<&TerminalBackendId>();
    let ids: Vec<u64> = query.iter(app.world()).map(|b| b.0).collect();
    assert_eq!(ids.len(), 3, "expected 3 terminal entities");

    // All IDs should be unique.
    let mut sorted = ids.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), 3, "all backend IDs should be unique");
}
