export { log, childLog, setLogSink, resetLogSink, type CoreLogger, type LogFn } from "@ts5250/base";
export { As400Error,
/** 旧名の互換シム（同一クラス）。新しいコードでは As400Error を使う */
Tn5250Error, describeSocketError, withSocketHint, type ErrorCode } from "@ts5250/base";
export { selfCheckDigitOk } from "./screen/field-validate.js";
export type { ScreenSnapshot, WriteExtent, Cell, Field, FieldAdjust, ContinuedPart, DbcsFieldType, SelfCheckKind, ScreenColor, CellKind, GuiConstructs, GuiSelectionField, GuiSelectionKind, GuiChoice, GuiWindow, GuiWindowBorder, GuiWindowBorderChars, GuiGridLine, GuiScrollBar } from "./screen/types.js";
export { screenLength, posToRowCol, rowColToPos, fieldAt, fieldStart, fieldById, fieldId, isInputField, nextInputField, prevInputField, tabPosition, backtabPosition, progressionTarget, progressionNumberOf, progressionStuck, screenText, findAllText, fieldAfterLabel, fieldInRowWith, AmbiguousMatchError, type ScreenSize, type MatchCandidate, type NarrowOptions } from "./screen/search.js";
export { Session5250, type ConnectOptions, type SessionState, type SendAidOptions, type SendAidResult, } from "./session/session.js";
export { aidCodeOf, aidKeyForCode, type AidKey } from "./session/aid-keys.js";
export { PrinterSession, type PrinterConnectOptions, type SpoolReport } from "./session/printer-session.js";
export { parseWdsf, GRID_COLOR, WDSF_TYPE, type WdsfEvent, type ParsedSelectionField, type ParsedWindow, type ParsedScrollBar, type ParsedChoice } from "./protocol/wdsf-parser.js";
export { terminalTypeFor, printerTerminalTypeFor, isDbcsCcsid } from "./session/terminal-type.js";
export type { Transport } from "./transport/types.js";
export { TcpTransport, type TcpConnectOptions } from "./transport/tcp.js";
export { TelnetLayer, type TelnetOptions } from "./telnet/telnet.js";
export { parseRecord, buildRecord, type ParsedRecord, type RecordHeaderFlags } from "./protocol/gds.js";
export { type PcCommandRequest, PCO_START, PCO_END } from "./protocol/pc-command.js";
export { TraceRecorder, parseTraceJsonl, bytesToHex, hexToBytes, type TraceEntry, type TraceRecorderOptions } from "./trace/trace.js";
export { ReplayTransport } from "./trace/replay.js";
export { assertIdentifier, isValidIdentifier, IDENTIFIER_PATTERN } from "@ts5250/base";
export { renderScreenHtml, renderScreenHistoryHtml, type ScreenHtmlMeta, type ScreenHtmlStyle, type TerminalPalette, type ShiftMarkView, type SbcsToggle, type SbcsReading, type ScreenHistoryEntry } from "./screen-html.js";
export { columnSeparatorRuns, type ColumnSeparatorRun, type ColumnSeparatorStyle } from "./screen/column-separator.js";
//# sourceMappingURL=index.d.ts.map