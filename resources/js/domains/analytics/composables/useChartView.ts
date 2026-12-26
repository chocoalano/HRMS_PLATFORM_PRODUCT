import { computed, ref } from 'vue';

/** A chart is drawn, or its numbers are shown as a table instead; the person says which. */
export function useChartView() {
    const asTable = ref(false);
    const label = computed(() => (asTable.value ? 'Tampilkan sebagai grafik' : 'Tampilkan sebagai tabel'));

    function toggle() {
        asTable.value = !asTable.value;
    }

    return { asTable, label, toggle };
}
