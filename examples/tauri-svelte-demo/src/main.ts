import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";

const target = document.getElementById("app");
if (!target) {
  throw new Error("루트 마운트 요소(#app)를 찾을 수 없습니다.");
}

mount(App, { target });
