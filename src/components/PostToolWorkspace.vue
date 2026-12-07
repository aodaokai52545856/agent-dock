<script setup lang="ts">
import { onMounted, ref } from "vue";
import PostToolPane from "./PostToolPane.vue";
import { DEFAULT_PROJECT, desktop, listProjects, type PostToolProject } from "../lib/posttool/api";

defineProps<{ active: boolean }>();
const projects = ref<PostToolProject[]>([]);
const current = ref("");
const error = ref("");
const storageKey = "posttool.activeProject.v1";

function select(project: PostToolProject) {
  if (!projects.value.some((item) => item.id === project.id)) projects.value.push(project);
  current.value = project.id;
  try {
    localStorage.setItem(storageKey, project.id);
  } catch { /* The selection still works in a storage-restricted WebView. */ }
}

async function load() {
  error.value = "";
  try {
    projects.value = desktop ? await listProjects() : [DEFAULT_PROJECT];
    let last: string | null = null;
    try { last = localStorage.getItem(storageKey); } catch { /* use the default */ }
    current.value = projects.value.find((p) => p.id === last)?.id ?? DEFAULT_PROJECT.id;
  } catch (e) {
    error.value = String(e);
  }
}
onMounted(load);
</script>

<template>
  <PostToolPane
    v-if="current"
    :key="current"
    :active="active"
    :project-id="current"
    :projects="projects"
    @select-project="select"
  />
  <div v-else class="posttool">
    <div class="pt-empty" role="status">
      {{ error || "正在读取 PostTool 项目…" }}
      <button v-if="error" @click="load">重试</button>
    </div>
  </div>
</template>
