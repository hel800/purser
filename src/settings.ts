import { mount } from "svelte";
import "./styles.css";
import Settings from "./Settings.svelte";
import { disableContextMenu } from "./lib/contextmenu";

disableContextMenu();

export default mount(Settings, { target: document.getElementById("app")! });
