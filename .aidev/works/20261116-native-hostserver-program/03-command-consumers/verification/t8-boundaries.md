# T8: 複数consumerの不変条件と検証範囲

T1..T7の実装と既存回帰を所有元へ対応付ける。新しい試験を実行した件数表ではない。Linux/Windowsの最終全行列はT8 receipt、反証と復元は各task receiptを参照する。本文をログへ出す入口や、旧Node/JSの互換入口は追加しない。

| 不変条件 | 単一の所有元 | 結線を反証する既存試験 |
|---|---|---|
| 全業務送信でsnapshotを無効化、未送信拒否/明示cache hitは保持 | `client/command.rs::OperationGuard::execute`内のbegin_exchange factory | `client_command/definition.rs::refresh_and_reuse_share_snapshot_but_any_business_send_invalidates_before_the_next_lookup`、`client_command/queue.rs::queue_input_limit_preserves_snapshot_and_counter_while_a_queue_send_invalidates_the_cache` |
| 取得二回とparse/build、queueのreturned imageが同じ操作Budgetに累積 | `client/command/definition.rs::definition_operation`と`client/command/queue.rs::receive_message`から渡すBudget | `client_command/definition.rs::reply_and_parser_cost_are_cumulative_and_parser_limit_is_a_raw_preserving_typed_failure`、`client_command/queue.rs::returned_zero_image_limit_is_a_raw_preserving_typed_error_and_next_operation_still_works` |
| terminalを解釈した後のtyped CPU超過でもReadyにしない | service/queue共通`client/command.rs::finish_typed`と最終guard期限、definitionはcompound guard | private `service_typed_interpretation_cannot_restore_ready_after_its_deadline`、`queue_typed_image_decode_cannot_finish_a_ready_socket_after_its_cpu_deadline`。T7反証はこの共通境界全体を迂回し両consumerで行動失敗 |
| 元入力はframe作成後・応答待ち前に消去所有を解放 | pure prepareの消費と`client/command/definition.rs::finish_defined` | `client_command/definition.rs::original_cl_argument_is_erased_before_waiting_for_the_command_reply`、T8追加の`cached_target_is_erased_before_waiting_for_the_command_reply`。返信を保留してfutureを保持した状態で実解放前の消去を観測。caller/OS/registerの全copyは対象外 |
| valid terminalのtyped失敗はrawを残す、wire失敗とは分ける | `DefinitionOperationReply`/`DefinedOperationReply`、`QueueReply`/`QueueOperationReply` | definitionのfresh build/malformed/redirected、queueのempty/API/typed失敗とhostRC、returned image Limitのpeer試験。Readyは期限内かつ共通RC/envelope条件のみ |
| XMLで受理した未知条件をCL対応済みへ昇格しない | `program/definition.rs`のmetadata分類→`program/cl.rs::build`の既知条件検査 | `program_definition.rs::unknown_types_structures_namespaces_and_validation_are_retained_without_support_claims`、`program_cl.rs::unknown_global_constraints_unsupported_types_and_missing_metadata_cannot_be_ignored` |
| 入力library selectorと返却識別を混同しない | `program::names`/definitionのidentity検査/cache key | `client_command/definition.rs::current_library_snapshot_can_be_acquired_but_build_does_not_invent_a_working_cl_fallback`。Current取得をCurrent CL実行成功へ広げない |
| 応答の仮想zeroと未返却availableは別 | `program/wire.rs::Output`のrange copy、queue returned-only owner、XMLのstored region | `program_message_queue.rs::legitimate_zero_data_materializes_only_returned_bytes_and_never_full_receiver_capacity`、`program_definition_retrieval.rs::fitting_available_with_unreturned_cdml_is_a_typed_dimension_failure`。binary zeroは保持、XML欠落は合成しない |

## 実測と未確認の境界

- 通常pure/peerは独自合成入力のみ。外部ホスト、ACS、Java、Nodeを使わない。compiled Node無しは同じ試験の再実行で、別のunique coverageではない
- 本子のSource観測は実ACS jarの事実と、許可済み実機への複数経路/反復へ紐づく。実XML・資格情報・job/library/device識別子・本文・digestは追跡しない
- Sourceでの定義取得/CL/キュー作用はnative Linux/Windowsの業務実行成功を示さない。安全native実機と全workspace/GUI統合は子05と親統合へ残す
- PCMLのparse/compile/値/実行は子04で実装する。本子のXML成功をPCML成功へ読み替えない
- `Delivery::PossiblySent`からremoteの未実行/取消/rollbackを推定しない。全action一要求、Foreverもlocal期限を維持、閉じた接続を自動再送/再接続しない

## T9追補: 移譲済み所有領域の保持量

正式review R1により、元Vecのlenとcapacityの差をClValue受入れ予算へ照合した。String/groupだけでなくDecimalも、同じSecretBytes ownerから保持capacityを参照する。`program_cl::decimal_retained_capacity_is_admitted_before_publishing_a_cl_value`は余分な確保を持つ1桁の元Vecに対し、capacity直前を拒否しexactを受理する。桁数/scale/値の意味、buffer複写/縮小、外部公開APIは変えない。元ownerの保持量と別ownerへのborrowを混ぜない。
