<script setup lang="ts">
import { ref, computed, onMounted, onBeforeUnmount, nextTick } from "vue";

export interface SelectOption {
  label: string;
  value: string;
}

const props = defineProps<{
  modelValue: string;
  options: SelectOption[];
  placeholder?: string;
}>();

const emit = defineEmits<{
  (e: "update:modelValue", val: string): void;
  (e: "change", val: string): void;
}>();

const isOpen = ref(false);
const triggerRef = ref<HTMLElement | null>(null);
const dropdownRef = ref<HTMLElement | null>(null);

const menuStyle = ref<Record<string, string>>({
  position: "fixed",
  top: "0px",
  left: "0px",
  width: "260px",
  zIndex: "99999",
});

const selectedLabel = computed(() => {
  const found = props.options.find((o) => o.value === props.modelValue);
  return found ? found.label : props.placeholder || "Выберите...";
});

function updatePosition() {
  if (!triggerRef.value) return;
  const rect = triggerRef.value.getBoundingClientRect();
  const menuHeight = Math.min(240, props.options.length * 36 + 10);
  const spaceBelow = window.innerHeight - rect.bottom;
  const openUpwards = spaceBelow < menuHeight && rect.top > menuHeight;
  const topPos = openUpwards ? Math.max(8, rect.top - menuHeight - 4) : rect.bottom + 4;

  menuStyle.value = {
    position: "fixed",
    top: `${Math.round(topPos)}px`,
    left: `${Math.round(rect.left)}px`,
    width: `${Math.round(rect.width)}px`,
    zIndex: "99999",
  };
}

async function onTriggerClick() {
  isOpen.value = !isOpen.value;
  if (isOpen.value) {
    await nextTick();
    updatePosition();
  }
}

function onSelectOption(val: string) {
  emit("update:modelValue", val);
  emit("change", val);
  isOpen.value = false;
}

function onDocumentMouseDown(e: MouseEvent) {
  if (!isOpen.value) return;
  const target = e.target as Node | null;
  if (!target) return;
  if (triggerRef.value?.contains(target)) return;
  if (dropdownRef.value?.contains(target)) return;
  isOpen.value = false;
}

onMounted(() => {
  document.addEventListener("mousedown", onDocumentMouseDown);
});

onBeforeUnmount(() => {
  document.removeEventListener("mousedown", onDocumentMouseDown);
});
</script>

<template>
  <div class="dark-select-wrap">
    <button
      ref="triggerRef"
      type="button"
      class="dark-select-trigger"
      :class="{ open: isOpen }"
      @click="onTriggerClick"
    >
      <span class="dark-select-text">{{ selectedLabel }}</span>
      <span class="dark-select-arrow">{{ isOpen ? "▲" : "▼" }}</span>
    </button>

    <Teleport to="body">
      <div
        v-if="isOpen"
        ref="dropdownRef"
        class="dark-select-portal-menu"
        :style="menuStyle"
      >
        <button
          v-for="opt in options"
          :key="opt.value"
          type="button"
          class="dark-select-option"
          :class="{ active: opt.value === modelValue }"
          @mousedown.prevent="onSelectOption(opt.value)"
        >
          {{ opt.label }}
        </button>
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.dark-select-wrap {
  width: 100%;
  display: block;
}

.dark-select-trigger {
  width: 100%;
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 8px;
  background: #0d172a;
  color: #f0f6ff;
  border: 1px solid #253b63;
  padding: 8px 10px;
  border-radius: 7px;
  font-size: 0.83rem;
  font-weight: 500;
  cursor: pointer;
  text-align: left;
  transition: border-color 0.15s ease, background 0.15s ease;
}

.dark-select-trigger:hover,
.dark-select-trigger.open {
  background: #12213d;
  border-color: #38bdf8;
}

.dark-select-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dark-select-arrow {
  font-size: 0.68rem;
  color: #7dd3fc;
  flex-shrink: 0;
}
</style>

<style>
.dark-select-portal-menu {
  max-height: 240px;
  overflow-y: auto;
  background: #0d182e;
  border: 1px solid #38bdf8;
  border-radius: 8px;
  box-shadow: 0 12px 30px rgba(2, 8, 23, 0.9);
  display: flex;
  flex-direction: column;
  padding: 4px;
  gap: 2px;
  pointer-events: auto;
}

.dark-select-option {
  width: 100%;
  background: transparent;
  color: #e2eeff;
  border: none;
  padding: 8px 10px;
  border-radius: 5px;
  font-size: 0.83rem;
  text-align: left;
  cursor: pointer;
  transition: background 0.12s ease, color 0.12s ease;
}

.dark-select-option:hover {
  background: #1a2f57;
  color: #ffffff;
}

.dark-select-option.active {
  background: #1d4ed8;
  color: #ffffff;
  font-weight: 700;
}
</style>
