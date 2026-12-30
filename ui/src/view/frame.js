/** The frame of every page of the panel. Its three parts keep their place, so changing page moves nothing. */
import { APP_NAME, logo } from "./brand.js";
import { element } from "./dom.js";
import { tool } from "./icons.js";

/** On the left the title and `note`, in the middle the way to the dashboard, on the right the app. */
export function framePage(document, { title, note }, { text, onDashboard }, body) {
  const dashboard = onDashboard && tool(document, { name: "columns", key: "dashboard", label: text.dashboard.open, onPress: onDashboard });
  return element(
    document,
    "div",
    { class: "tt-page" },
    element(
      document,
      "header",
      { class: "tt-top" },
      element(document, "div", { class: "tt-subject" }, element(document, "span", { class: "tt-name" }, title), ...(note ? [note] : [])),
      element(document, "div", { class: "tt-middle" }, ...(dashboard ? [dashboard] : [])),
      element(document, "div", { class: "tt-brand" }, element(document, "span", {}, APP_NAME), logo(document)),
    ),
    element(document, "div", { class: "tt-body" }, ...body),
  );
}

/** The page when there is no provider to show. */
export const messagePage = (document, message, context) =>
  framePage(document, { title: "" }, context, [element(document, "p", { class: "tt-message" }, message)]);
