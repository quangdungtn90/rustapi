<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import { Compartment, EditorState, type Extension } from "@codemirror/state";
import {
  EditorView,
  drawSelection,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
  placeholder as cmPlaceholder,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import {
  HighlightStyle,
  bracketMatching,
  foldAll,
  foldGutter,
  foldKeymap,
  syntaxHighlighting,
  unfoldAll,
} from "@codemirror/language";
import { json } from "@codemirror/lang-json";
import { openSearchPanel, search, searchKeymap } from "@codemirror/search";
import { tags } from "@lezer/highlight";
import type { ThemeMode } from "@/types/settings";

const props = withDefaults(
  defineProps<{
    modelValue: string;
    language?: "json" | "text";
    readOnly?: boolean;
    theme?: ThemeMode;
    placeholder?: string;
    lineWrap?: boolean;
  }>(),
  {
    language: "text",
    readOnly: false,
    theme: "dark",
    placeholder: "",
    lineWrap: false,
  },
);

const emit = defineEmits<{
  (e: "update:modelValue", value: string): void;
}>();

const containerRef = ref<HTMLDivElement | null>(null);
let view: EditorView | null = null;
let isSyncingFromProp = false;

const languageCompartment = new Compartment();
const readOnlyCompartment = new Compartment();
const themeCompartment = new Compartment();
const wrapCompartment = new Compartment();

const baseTheme = EditorView.theme({
  "&": {
    height: "100%",
    backgroundColor: "var(--bg-input)",
    color: "var(--text-primary)",
    fontSize: "12.5px",
    fontFamily: "var(--font-mono)",
  },
  ".cm-scroller": {
    overflow: "auto",
    fontFamily: "var(--font-mono)",
    lineHeight: "1.55",
  },
  ".cm-content": {
    caretColor: "var(--accent-primary)",
    padding: "8px 0",
  },
  ".cm-gutters": {
    backgroundColor: "var(--bg-surface)",
    color: "var(--text-muted)",
    borderRight: "1px solid var(--border-subtle)",
    userSelect: "none",
  },
  ".cm-lineNumbers .cm-gutterElement": {
    padding: "0 4px 0 10px",
    minWidth: "28px",
  },
  ".cm-foldGutter": {
    width: "20px",
  },
  ".cm-foldGutter .cm-gutterElement": {
    display: "flex",
    alignItems: "center",
    justifyContent: "center",
    padding: "0 2px",
  },
  ".cm-fold-chevron": {
    display: "inline-flex",
    alignItems: "center",
    justifyContent: "center",
    width: "16px",
    height: "16px",
    borderRadius: "4px",
    color: "var(--text-muted)",
    cursor: "pointer",
    transition: "color 0.12s ease, background-color 0.12s ease",
  },
  ".cm-fold-chevron:hover": {
    color: "var(--text-primary)",
    backgroundColor: "var(--bg-active)",
  },
  ".cm-fold-chevron svg": {
    width: "12px",
    height: "12px",
    transition: "transform 0.12s ease",
  },
  ".cm-fold-chevron.is-open svg": {
    transform: "rotate(90deg)",
  },
  ".cm-foldPlaceholder": {
    backgroundColor: "var(--bg-elevated)",
    color: "var(--accent-primary)",
    border: "1px solid var(--border-strong)",
    borderRadius: "4px",
    padding: "0 6px",
    margin: "0 4px",
    fontSize: "11px",
    lineHeight: "1.3",
    cursor: "pointer",
  },
  ".cm-foldPlaceholder:hover": {
    backgroundColor: "var(--bg-active)",
  },
  ".cm-activeLineGutter": {
    backgroundColor: "var(--bg-hover)",
    color: "var(--text-primary)",
  },
  ".cm-activeLine": {
    backgroundColor: "rgba(88, 166, 255, 0.06)",
  },
  ".cm-selectionBackground, ::selection": {
    backgroundColor: "rgba(88, 166, 255, 0.25) !important",
  },
  "&.cm-focused": {
    outline: "none",
  },
  ".cm-panels": {
    backgroundColor: "var(--bg-surface)",
    color: "var(--text-primary)",
    borderBottom: "1px solid var(--border-default)",
  },
  ".cm-search": {
    fontSize: "12px",
    padding: "4px 8px",
  },
  ".cm-textfield": {
    backgroundColor: "var(--bg-input)",
    color: "var(--text-primary)",
    border: "1px solid var(--border-default)",
    borderRadius: "4px",
  },
  ".cm-button": {
    backgroundImage: "none",
    backgroundColor: "var(--bg-elevated)",
    color: "var(--text-primary)",
    border: "1px solid var(--border-default)",
    borderRadius: "4px",
  },
});

const darkHighlight = HighlightStyle.define([
  { tag: tags.propertyName, color: "#79c0ff" },
  { tag: tags.string, color: "#a5d6ff" },
  { tag: tags.number, color: "#ffa657" },
  { tag: tags.bool, color: "#ff7b72" },
  { tag: tags.null, color: "#d2a8ff" },
  { tag: tags.punctuation, color: "#8b949e" },
]);

const lightHighlight = HighlightStyle.define([
  { tag: tags.propertyName, color: "#0550ae" },
  { tag: tags.string, color: "#0a3069" },
  { tag: tags.number, color: "#953800" },
  { tag: tags.bool, color: "#cf222e" },
  { tag: tags.null, color: "#8250df" },
  { tag: tags.punctuation, color: "#57606a" },
]);

function getLanguageExtension(lang: "json" | "text"): Extension {
  return lang === "json" ? json() : [];
}

function getThemeExtension(mode: ThemeMode): Extension {
  return [
    baseTheme,
    syntaxHighlighting(mode === "dark" ? darkHighlight : lightHighlight),
  ];
}

function getReadOnlyExtension(ro: boolean): Extension {
  return [EditorState.readOnly.of(ro), EditorView.editable.of(!ro)];
}

function getWrapExtension(wrap: boolean): Extension {
  return wrap ? EditorView.lineWrapping : [];
}

function createFoldMarker(open: boolean): HTMLElement {
  const wrapper = document.createElement("span");
  wrapper.className = `cm-fold-chevron ${open ? "is-open" : "is-closed"}`;
  wrapper.title = open ? "Collapse block" : "Expand block";
  wrapper.setAttribute("aria-label", open ? "Collapse block" : "Expand block");

  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "2.25");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");

  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", "m9 18 6-6-6-6");
  svg.appendChild(path);
  wrapper.appendChild(svg);

  return wrapper;
}

function triggerSearch(): void {
  if (view) {
    openSearchPanel(view);
  }
}

function triggerFoldAll(): void {
  if (view) {
    foldAll(view);
  }
}

function triggerUnfoldAll(): void {
  if (view) {
    unfoldAll(view);
  }
}

defineExpose({ triggerSearch, triggerFoldAll, triggerUnfoldAll });

onMounted(() => {
  if (!containerRef.value) return;

  const state = EditorState.create({
    doc: props.modelValue,
    extensions: [
      lineNumbers(),
      foldGutter({ markerDOM: createFoldMarker }),
      highlightActiveLine(),
      highlightActiveLineGutter(),
      bracketMatching(),
      drawSelection(),
      history(),
      search({ top: true }),
      keymap.of([
        ...defaultKeymap,
        ...historyKeymap,
        ...foldKeymap,
        ...searchKeymap,
        indentWithTab,
      ]),
      cmPlaceholder(props.placeholder),
      languageCompartment.of(getLanguageExtension(props.language)),
      readOnlyCompartment.of(getReadOnlyExtension(props.readOnly)),
      themeCompartment.of(getThemeExtension(props.theme)),
      wrapCompartment.of(getWrapExtension(props.lineWrap)),
      EditorView.updateListener.of((update) => {
        if (update.docChanged && !isSyncingFromProp) {
          emit("update:modelValue", update.state.doc.toString());
        }
      }),
    ],
  });

  view = new EditorView({
    state,
    parent: containerRef.value,
  });
});

watch(
  () => props.modelValue,
  (nextValue) => {
    if (!view) return;
    const current = view.state.doc.toString();
    if (nextValue === current) return;
    isSyncingFromProp = true;
    view.dispatch({
      changes: { from: 0, to: current.length, insert: nextValue },
    });
    isSyncingFromProp = false;
  },
);

watch(
  () => props.language,
  (nextLang) => {
    view?.dispatch({
      effects: languageCompartment.reconfigure(getLanguageExtension(nextLang)),
    });
  },
);

watch(
  () => props.readOnly,
  (nextRo) => {
    view?.dispatch({
      effects: readOnlyCompartment.reconfigure(getReadOnlyExtension(nextRo)),
    });
  },
);

watch(
  () => props.theme,
  (nextTheme) => {
    view?.dispatch({
      effects: themeCompartment.reconfigure(getThemeExtension(nextTheme)),
    });
  },
);

watch(
  () => props.lineWrap,
  (nextWrap) => {
    view?.dispatch({
      effects: wrapCompartment.reconfigure(getWrapExtension(nextWrap)),
    });
  },
);

onBeforeUnmount(() => {
  view?.destroy();
  view = null;
});
</script>

<template>
  <div ref="containerRef" class="code-editor-root" />
</template>

<style scoped>
.code-editor-root {
  width: 100%;
  height: 100%;
  min-height: 0;
  overflow: hidden;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm);
}
</style>
