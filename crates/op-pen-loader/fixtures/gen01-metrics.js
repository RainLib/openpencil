/**
 * @schema 2.26
 * @input jan: number(min=0, max=100) = 28
 * @input feb: number(min=0, max=100) = 54
 * @input mar: number(min=0, max=100) = 82
 */
const chart = [{ type: "text", name: "Title", x: 16, y: 14,
  content: "Monthly scores", fontSize: 18, fill: "#0F172A" }];
const lane = Math.max(0, pencil.width - 112);
const pitch = (pencil.height - 67) / 3;
for (const [i, month] of ["Jan", "Feb", "Mar"].entries()) {
  const score = pencil.input[month.toLowerCase()];
  const y = 58 + pitch * i;
  chart.push({ type: "text", name: month, content: month, x: 16, y,
    fontSize: 13, fill: "#475569" });
  chart.push({ type: "rectangle", name: `${month} track`, x: 68, y,
    width: lane, height: 16, cornerRadius: 3, fill: "#E2E8F0" });
  if (score > 0) chart.push({ type: "rectangle", name: `${month} bar`, x: 68, y,
    width: lane * score / 100, height: 16, cornerRadius: 3, fill: "#10B981" });
  chart.push({ type: "text", name: `${month} score`, content: String(score),
    x: 76 + lane, y, fontSize: 13, fill: "#0F172A" });
}
return chart;
