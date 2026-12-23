// The free edition needs no licence code and asks no server for one.
import { h } from "./ui";

export const licenceCard = (_onchange: () => void) =>
  h("section", { class: "card" },
    h("h2", {}, "Gói & bản quyền"),
    h("p", { class: "muted" }, "Bản miễn phí, dùng cho mục đích phi thương mại. Không cần mã, không hết hạn."));
