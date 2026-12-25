import { mount } from "./mount.tsx";

// ?project=name opens a project at once
mount(document.getElementById("root")!, { project: new URLSearchParams(location.search).get("project") ?? undefined });
