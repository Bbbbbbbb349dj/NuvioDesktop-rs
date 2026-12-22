//! TST-08 / LXV-03: Tauri commands resolved through the real IPC path (`tauri::test` mock
//! runtime). A command argument `tauri::State<'_, T>` needs `T` in the state manager; the
//! external player list and the controller switch took `State<ActiveApi>`, which is never
//! managed, so every call failed with "state not managed". `ActiveApi` is a `CommandArg` that
//! reads the active account from the managed `Shell`.

use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
use tauri::webview::InvokeRequest;

fn invoke(
    webview: &tauri::WebviewWindow<tauri::test::MockRuntime>,
    cmd: &str,
    body: Value,
) -> Result<Value, Value> {
    get_ipc_response(
        webview,
        InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: if cfg!(windows) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            }
            .parse()
            .unwrap(),
            body: InvokeBody::Json(body),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|body| body.deserialize::<Value>().unwrap())
}

#[test]
fn external_player_and_controller_commands_reach_the_active_account() {
    let dir = tempfile::tempdir().unwrap();
    let shell = crate::auth::Shell::open_local(dir.path().join("data"), dir.path().join("cache")).unwrap();
    let app = mock_builder()
        .manage(shell)
        .invoke_handler(tauri::generate_handler![
            crate::external_player::external_players_list,
            crate::controller::controller_input_get,
            crate::controller::controller_input_set,
        ])
        .build(mock_context(noop_assets()))
        .unwrap();
    let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();

    // The detection runs (read only) and answers a list, whatever this machine has installed.
    let players = invoke(&webview, "external_players_list", json!({ "refresh": true }));
    assert!(matches!(players, Ok(Value::Array(_))), "{players:?}");

    assert_eq!(
        invoke(&webview, "controller_input_get", json!({})),
        Ok(json!(true))
    );
    assert_eq!(
        invoke(&webview, "controller_input_set", json!({ "enabled": false })),
        Ok(json!(false))
    );
    assert_eq!(
        invoke(&webview, "controller_input_get", json!({})),
        Ok(json!(false))
    );
    assert_eq!(
        invoke(&webview, "controller_input_set", json!({ "enabled": true })),
        Ok(json!(true))
    );
}

#[test]
fn commands_without_an_active_account_say_so() {
    let dir = tempfile::tempdir().unwrap();
    let shell = crate::auth::Shell::open_local(dir.path().join("data"), dir.path().join("cache")).unwrap();
    shell.sign_out_for_tests();
    let app = mock_builder()
        .manage(shell)
        .invoke_handler(tauri::generate_handler![
            crate::external_player::external_players_list
        ])
        .build(mock_context(noop_assets()))
        .unwrap();
    let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    // Not "state not managed for field `api`".
    assert_eq!(
        invoke(&webview, "external_players_list", json!({ "refresh": true })),
        Err(json!("No active account"))
    );
}
