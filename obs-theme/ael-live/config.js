// Stream details shown by every AEL Live overlay. Edit here, then press Refresh on a Browser Source in OBS
// (or switch scenes: sources reload when their scene becomes active).
window.AEL_CONFIG = {
  // Top bar and lower labels.
  host: "Ega Gofur",
  handle: "@egagofur",
  site: "ael.egagofur.studio",
  topic: "Building with AI Engineering Loop",
  // The four gates on the Starting Soon progress row and in the Screen + Cam run panel.
  gates: ["Specify", "Make", "Review", "Deliver"],
  // Which gate the run panel marks as current (0-based). -1 marks none.
  now: 1,
  // Starting Soon countdown, in minutes. It restarts each time the scene goes to program.
  countdownMinutes: 5,
};
