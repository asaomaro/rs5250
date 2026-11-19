# 検証 — TN5250拡張窓

## T1

LinuxとWindowsネイティブのTN5250 `client,printer` と全ターゲットは各35バイナリ・492件に成功しました。LinuxのClippyも通過しました。右端をまたぐ宣言、0寸法、ラベル範囲・現在参照の拒否、所有された公開データ、保持・作業上限、SysReqを退避しても現役窓の配列を複製しないことを確認しました。

窓を保持バイトへ算入しない変異では `windows_count_toward_retained_candidate_and_projection_storage` が失敗し、復元後に成功しました。

## T2

LinuxとWindowsネイティブのTN5250 `client,printer` と全ターゲットは各35バイナリ・500件に成功しました。LinuxのClippyも通過しました。D9/51・52・59・5Fの構造・寿命、SOH・CFT・CU・CUA、SysReq中の形式クリアと解除、保持上限、F11の否定応答と先行文字、保留テープの打ち切りを確認しました。

初回の回帰で、完全な不正D9/5Fを旧来のfatal扱いとしていたテストと、CFTで施錠されたSysReqのResetを解除と見なすテストが失敗しました。前者は完全な指定のsenseと切断された指定の候補破棄の両方を確認し、後者は受理されるAttn経路を使用しました。

窓オーダーの否定応答後も後続オーダーを実行する変異では `window_sense_completes_the_valid_prefix_and_does_not_execute_the_suffix` が失敗し、復元後に成功しました。窓併存時のネット保存・復帰はT5まで明示的な未対応としています。

## T3

LinuxとWindowsネイティブのTN5250 `client,printer` と全ターゲットは各35バイナリ・504件に成功しました。LinuxのClippyも通過しました。F10のセル配置と装飾、CCSID 37/939の通常文字と非表示のラベル、平面をまたぐ右端、窓が覆う罫線だけの消去、F14のD9/59とD9/5Fの各削除後に物理文字が保持されることを確認しました。

ホストが定義した罫線の置き場を消さない変異では `window_painting_erases_only_grid_cells_in_its_flat_extent` が失敗し、復元後に成功しました。

## T4

LinuxとWindowsネイティブのTN5250 `client,printer` と全ターゲットは各35バイナリ・506件に成功しました。LinuxのClippyも通過しました。F4の上下と解除、現在窓の削除で前の窓へ戻らないこと、F12の48通りをCCSID 37と939で照合しました。物理位置477から上で877に至る経路を含みます。

通常移動だけを採用する変異では `window_navigation_matches_the_right_edge_crossover_observations` が失敗し、復元後に成功しました。

## T5

LinuxとWindowsネイティブのTN5250 `client,printer` と全ターゲットは各35バイナリ・510件に成功しました。LinuxのClippyも通過しました。全画面の異寸復帰、罫線と窓末尾の併存、解除済みの現在参照、部分保存の現在参照なしと領域外文字、空の保存、WEC・SysReqの途中とローカル解除、壊れた末尾・保持と保存の上限を確認しました。

復帰で窓一覧を空のままにする変異では `full_window_snapshot_recovers_its_geometry_grid_and_unrestricted_reference` が失敗し、復元後に成功しました。

## T6

LinuxとWindowsネイティブで公開 `display_window` の1件が成功しました。正確なsense応答、先行文字と後続WTD、公開画面を読んだ後の移動と上矢印の補正を確認しました。両OSでNode.jsの無いPATHからスタンドアロンの `replay_session_probe --self-check` を起動し、窓・タイトル・罫線を消したあと復帰する画面を確認しました。

自己応答を戻す段で窓一覧だけを復帰させない変異は合成公開プローブが失敗し、復元後は元のJSONで成功しました。

## 失敗の証跡 R1

Linuxのclient・printer全体試験で、HTTPサーバー終了時の接続確認が1件失敗しました。

```text
running 15 tests
test common_parser_rejects_unknown_duplicate_missing_and_invalid_options ... ok
test pre_cancelled_start_does_not_read_assets_or_open_a_listener ... ok
test invalid_assets_and_occupied_listener_are_fixed_errors ... ok
test state_path_inside_web_root_is_refused_before_creating_any_files ... ok
test lifecycle_can_be_used_from_an_existing_tokio_runtime ... FAILED
test symlinks_and_special_files_are_rejected_in_permitted_trees ... ok
test repo_foundation_assets_are_served_directly_without_a_frontend_build ... ok
test configured_state_lock_lives_until_server_shutdown ... ok
test generic_utf8_html_needs_no_framework_marker_and_invalid_roots_are_rejected ... ok
test static_snapshot_does_not_follow_subsequent_disk_changes ... ok
test health_and_static_assets_are_real_http_without_legacy_bootstrap ... ok
test native_server_refuses_invalid_state_key_without_logging_its_input ... ok
test unsupported_routes_and_unsafe_paths_do_not_fall_through_to_html ... ok
test snapshot_limits_apply_before_unbounded_allocation ... ok
test shutdown_drop_and_open_connections_release_the_owned_listener ... ok

failures:

---- lifecycle_can_be_used_from_an_existing_tokio_runtime stdout ----

thread 'lifecycle_can_be_used_from_an_existing_tokio_runtime' (3652204) panicked at crates/server/tests/server.rs:433:9:
assertion failed: TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    lifecycle_can_be_used_from_an_existing_tokio_runtime

test result: FAILED. 14 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.05s
```

### T7 非表示枠

LinuxとWindowsネイティブでTN5250のclient・printer全ターゲット各512件が成功しました。CCSID 37と939それぞれで4種の非表示属性を確認しました。修正前の回帰試験は公開に193〜200が残るため失敗し、修正後は公開窓と公開スナップショットの8枠値が空白です。ネット保存・復帰後の内部値は一致しました。

R1のサーバー試験は既存のテストバイナリで単体30回と全15件を12回再実行し、再現しませんでした。原因は未確認です。正式再試験では起動確認とworkspaceテストの実行を重ねません。
