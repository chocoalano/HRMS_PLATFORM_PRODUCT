<script setup lang="ts">
import { computed, ref } from 'vue';

import { Button } from '@/shared/components/ui/button';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';

/** Picking several people from a list, found by name or number. */
const props = defineProps<{ id: string; people: { id: number; name: string; number: string }[] }>();
const chosen = defineModel<number[]>({ required: true });

const search = ref('');
const shown = computed(() => {
    const word = search.value.trim().toLowerCase();

    return props.people.filter((person) => `${person.name} ${person.number}`.toLowerCase().includes(word));
});

function toggle(id: number, on: boolean | 'indeterminate') {
    chosen.value = on === true ? [...chosen.value, id] : chosen.value.filter((one) => one !== id);
}

function chooseShown() {
    chosen.value = [...new Set([...chosen.value, ...shown.value.map((person) => person.id)])];
}
</script>

<template>
    <div class="flex flex-col gap-2">
        <Input :id="id" v-model="search" type="search" placeholder="Cari nama atau nomor karyawan" />
        <div class="flex flex-wrap items-center justify-between gap-2 text-sm text-muted-foreground">
            <span>{{ chosen.length }} dipilih</span>
            <span class="flex gap-1">
                <Button type="button" size="sm" variant="ghost" :disabled="!shown.length" @click="chooseShown">
                    Pilih semua yang tampil
                </Button>
                <Button type="button" size="sm" variant="ghost" :disabled="!chosen.length" @click="chosen = []">
                    Kosongkan
                </Button>
            </span>
        </div>
        <ul class="max-h-56 divide-y overflow-y-auto rounded-lg border">
            <li v-for="person in shown" :key="person.id" class="flex items-center gap-3 px-3 py-2">
                <Checkbox
                    :id="`${id}-${person.id}`"
                    :model-value="chosen.includes(person.id)"
                    @update:model-value="toggle(person.id, $event)"
                />
                <Label :for="`${id}-${person.id}`" class="font-normal">
                    {{ person.name }} <span class="text-muted-foreground">({{ person.number }})</span>
                </Label>
            </li>
            <li v-if="!shown.length" class="px-3 py-2 text-sm text-muted-foreground">Tidak ada karyawan yang cocok.</li>
        </ul>
    </div>
</template>
