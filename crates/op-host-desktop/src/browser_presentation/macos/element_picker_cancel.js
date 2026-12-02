// Ordered with installation in the same private, main-frame content world.
const serial = BigInt(generation);
if (serial >= (globalThis.__openPencilPickerGeneration ?? -1n)) {
  globalThis.__openPencilPickerGeneration = serial;
  globalThis.__openPencilPick?.cancel();
}
return true;
