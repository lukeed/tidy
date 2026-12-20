<script setup lang="ts">
import { computed, ref, watch, onMounted } from 'vue'
import type { Release, Package } from './types'
import Badge from './Badge.vue'

const props = withDefaults(defineProps<{ pkg: Package; releases: Release[]; pageSize?: number; filter?: string }>(), { pageSize: 20, filter: '' })
const emit = defineEmits<{ (e: 'select', release: Release): void; (e: 'page', page: number): void }>()

const page = ref(1)
const sortKey = ref<'version' | 'date' | 'downloads'>('date')
const ascending = ref(false)
const expanded = ref(new Set<string>())

const filtered = computed(() => props.releases.filter(r => !props.filter || r.version.includes(props.filter) || r.notes?.toLowerCase().includes(props.filter.toLowerCase())))
const sorted = computed(() => {
  let list = [...filtered.value]
  list.sort((a, b) => {
    let left = a[sortKey.value], right = b[sortKey.value]
    return (left < right ? -1 : left > right ? 1 : 0) * (ascending.value ? 1 : -1)
  })
  return list
})
const pages = computed(() => Math.max(1, Math.ceil(sorted.value.length / props.pageSize)))
const visible = computed(() => sorted.value.slice((page.value - 1) * props.pageSize, page.value * props.pageSize))

watch(() => props.filter, () => { page.value = 1 })
watch(page, value => emit('page', value))

onMounted(() => {
  let saved = localStorage.getItem(`sort:${props.pkg.name}`)
  if (saved) { let [key, dir] = saved.split(':'); sortKey.value = key as typeof sortKey.value; ascending.value = dir === 'asc' }
})

function toggle(key: typeof sortKey.value) {
  if (sortKey.value === key) ascending.value = !ascending.value
  else { sortKey.value = key; ascending.value = false }
  localStorage.setItem(`sort:${props.pkg.name}`, `${sortKey.value}:${ascending.value ? 'asc' : 'desc'}`)
}

const formatDate = (iso: string) => new Intl.DateTimeFormat(undefined, { year: 'numeric', month: 'short', day: 'numeric' }).format(new Date(iso))
</script>

<template>
  <section class="release-table" :aria-busy="!releases.length">
    <header>
      <h2>{{ pkg.name }} <small v-if="pkg.description">— {{ pkg.description }}</small></h2>
      <p class="count">{{ filtered.length }} of {{ releases.length }} releases</p>
    </header>
    <table>
      <thead>
        <tr>
          <th v-for="column in (['version', 'date', 'downloads'] as const)" :key="column" :class="{ active: sortKey === column, asc: ascending }" @click="toggle(column)" scope="col">{{ column }}<span v-if="sortKey === column" aria-hidden="true">{{ ascending ? '▲' : '▼' }}</span></th>
          <th scope="col"><span class="sr-only">Actions</span></th>
        </tr>
      </thead>
      <tbody>
        <template v-for="release in visible" :key="release.id">
          <tr :class="{ prerelease: release.prerelease, expanded: expanded.has(release.id) }" @click="emit('select', release)">
            <td><code>{{ release.version }}</code> <Badge v-if="release.prerelease" tone="warn">pre</Badge><Badge v-else-if="release.version === pkg.latest" tone="ok">latest</Badge></td>
            <td><time :datetime="release.date">{{ formatDate(release.date) }}</time></td>
            <td class="numeric">{{ release.downloads.toLocaleString() }}</td>
            <td>
              <button type="button" :aria-expanded="expanded.has(release.id)" @click.stop="expanded.has(release.id) ? expanded.delete(release.id) : expanded.add(release.id)">Notes</button>
            </td>
          </tr>
          <tr v-if="expanded.has(release.id)" class="notes">
            <td colspan="4"><div v-if="release.notes" v-html="release.notes"></div><p v-else class="muted">No notes for this release.</p></td>
          </tr>
        </template>
        <tr v-if="!visible.length"><td colspan="4" class="empty">Nothing matches <q>{{ filter }}</q>.</td></tr>
      </tbody>
    </table>
    <nav v-if="pages > 1" class="pager" aria-label="Pages">
      <button :disabled="page === 1" @click="page--">Previous</button>
      <span>Page {{ page }} of {{ pages }}</span>
      <button :disabled="page === pages" @click="page++">Next</button>
    </nav>
    <slot name="footer" :total="filtered.length" :page="page" />
  </section>
</template>

<style scoped lang="scss">
$border: #e5e7eb;
.release-table {
  table { width: 100%; border-collapse: collapse; }
  th, td { padding: .5rem .75rem; border-bottom: 1px solid $border; text-align: left }
  th { cursor: pointer; user-select: none; &.active { color: var(--accent) } }
  tr.prerelease td:first-child code { opacity: .7 }
  .numeric { text-align: right; font-variant-numeric: tabular-nums }
  .notes td { background: color-mix(in srgb, var(--accent) 5%, transparent) }
  .pager { display: flex; gap: 1rem; align-items: center; justify-content: flex-end; margin-top: 1rem }
}
</style>
