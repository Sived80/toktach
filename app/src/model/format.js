/** Numbers to short text. */

const NOT_KNOWN = "\u2013";

/** Rounded down, so that 100% always means that nothing is left. */
export const formatPercent = (percent) => (percent === null ? NOT_KNOWN : `${Math.floor(percent)}%`);

/** The two largest units: "2h 8m", "6d 23h". */
export function formatDuration(minutes, units) {
  const parts = [
    [Math.floor(minutes / 1440), units.day],
    [Math.floor(minutes / 60) % 24, units.hour],
    [minutes % 60, units.minute],
  ];
  const first = parts.findIndex(([amount]) => amount > 0);
  const shown = first < 0 ? [parts[2]] : parts.slice(first, first + 2).filter(([amount]) => amount > 0);
  return shown.map(([amount, unit]) => `${amount}${unit}`).join(" ");
}

/** The hour, with the day when it is a day away or more. Both instants are in Unix seconds. */
export function formatInstant(instant, now, locale, timeZone) {
  const day = instant - now >= 86_400 ? { weekday: "short" } : {};
  return new Intl.DateTimeFormat(locale, { ...day, hour: "2-digit", minute: "2-digit", timeZone }).format(instant * 1000);
}

const CENT = 0.01;

/** Money of an estimate. Less than a cent is not nothing. `short` leaves out cents that are zero. */
export function formatMoney(value, currency, locale, { short = false } = {}) {
  if (value === null) return NOT_KNOWN;
  const digits = short && Number.isInteger(value) ? 0 : 2;
  const form = { style: "currency", currency, currencyDisplay: "narrowSymbol", minimumFractionDigits: digits, maximumFractionDigits: digits };
  const write = new Intl.NumberFormat(locale, form);
  return value > 0 && value < CENT ? `<${write.format(CENT)}` : write.format(value);
}

/** What a euro is worth, with the four decimals of the official rate: "€1 = $1.0677". It stays on one line. */
export function formatExchange(dollars, locale) {
  const write = (value, currency, digits) => new Intl.NumberFormat(locale, { style: "currency", currency, currencyDisplay: "narrowSymbol", minimumFractionDigits: digits, maximumFractionDigits: digits }).format(value);
  return `${write(1, "EUR", 0)} = ${write(dollars, "USD", 4)}`.replaceAll(" ", "\u00a0");
}

/** A large count in short: "4.2M". */
export function formatCount(value, locale) {
  if (value === null) return NOT_KNOWN;
  return new Intl.NumberFormat(locale, { notation: "compact", maximumFractionDigits: 1 }).format(value);
}

/** An amount of which a part is missing is at least what is written. */
export const formatAmount = ({ value, partial }, write) => (partial && value !== null ? `\u2265 ${write(value)}` : write(value));

/** Calendar days have no hour and no time zone. */
const dayForm = (locale, form) => new Intl.DateTimeFormat(locale, { ...form, timeZone: "UTC" });
export const formatDay = (day, locale, form = { day: "numeric", month: "short" }) => dayForm(locale, form).format(Date.parse(day));
export const formatDays = (first, last, locale) =>
  dayForm(locale, { day: "numeric", month: "long", year: "numeric" }).formatRange(Date.parse(first), Date.parse(last));

/** The calendar day of an instant, where the user is. */
export function dayOf(milliseconds) {
  const date = new Date(milliseconds);
  return [date.getFullYear(), date.getMonth() + 1, date.getDate()].map((part) => String(part).padStart(2, "0")).join("-");
}

/** Short amounts with their unit: "1.8s", "4.6 GB". */
const amount = (unit, unitDisplay) => (value, locale) =>
  new Intl.NumberFormat(locale, { style: "unit", unit, unitDisplay, maximumFractionDigits: 1 }).format(value);
export const formatSeconds = amount("second", "narrow");
export const formatGigabytes = amount("gigabyte", "short");
