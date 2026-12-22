<script setup lang="ts">
import { UserMinusIcon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { useCommittee } from '../composables/useResults';
import type { CommitteeMember, PersonOption } from '../types/performance';

const props = defineProps<{
    tenant: string;
    cycle: number;
    members: CommitteeMember[];
    candidates: PersonOption[];
    departments: string[];
    editable: boolean;
}>();

const { form, error, removing, busy, toggle, save, remove } = useCommittee(props.tenant, () => props.cycle);
const choices = computed(() => props.candidates.map((one) => ({ value: String(one.id), label: one.name })));
const asking = computed({ get: () => removing.value !== null, set: (now) => !now && (removing.value = null) });
const covers = (member: CommitteeMember) => member.departments?.join(', ') ?? 'Semua departemen';
</script>

<template>
    <Card>
        <CardHeader class="flex flex-col gap-1">
            <h2 class="text-base font-medium">Komite kalibrasi</h2>
            <p class="text-sm text-muted-foreground">
                Hanya anggota yang bisa mengubah skor, hanya untuk departemennya, dan tidak pernah untuk dirinya.
            </p>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <p v-if="!members.length" class="text-sm text-muted-foreground" role="status">
                Belum ada komite. Tanpa komite, skor terbit sama dengan skor terhitung.
            </p>
            <ul v-else class="divide-y">
                <li v-for="one in members" :key="one.employee_id" class="flex items-center justify-between gap-2 py-2">
                    <span class="min-w-0 break-words">
                        {{ one.name }}
                        <span class="block text-sm text-muted-foreground">{{ covers(one) }}</span>
                    </span>
                    <Button
                        v-if="editable"
                        variant="ghost"
                        size="icon-sm"
                        :aria-label="`Keluarkan ${one.name} dari komite`"
                        @click="removing = { id: one.employee_id, name: one.name }"
                    >
                        <UserMinusIcon aria-hidden="true" />
                    </Button>
                </li>
            </ul>
            <form v-if="editable" class="flex flex-col gap-3" @submit.prevent="save">
                <div class="flex flex-col gap-1">
                    <Label for="committee-person">Tambah atau ubah anggota</Label>
                    <OptionSelect
                        id="committee-person"
                        v-model="form.employee_id"
                        :options="choices"
                        class="w-full sm:w-80"
                    />
                </div>
                <div class="flex items-center gap-3">
                    <Checkbox
                        id="committee-all"
                        :model-value="form.all_departments"
                        @update:model-value="(on) => (form.all_departments = on === true)"
                    />
                    <Label for="committee-all" class="font-normal">Semua departemen</Label>
                </div>
                <div
                    v-if="!form.all_departments"
                    role="group"
                    aria-labelledby="committee-departments"
                    class="flex flex-col gap-2"
                >
                    <p id="committee-departments" class="text-sm font-medium">Departemen</p>
                    <ul class="max-h-40 overflow-y-auto rounded-lg border p-2">
                        <li v-for="(name, at) in departments" :key="name" class="flex items-center gap-3 px-1 py-1.5">
                            <Checkbox
                                :id="`committee-department-${at}`"
                                :model-value="form.departments.includes(name)"
                                @update:model-value="(on) => toggle(name, on === true)"
                            />
                            <Label :for="`committee-department-${at}`" class="font-normal">{{ name }}</Label>
                        </li>
                        <li v-if="!departments.length" class="px-1 py-1.5 text-sm text-muted-foreground">
                            Belum ada di data karyawan.
                        </li>
                    </ul>
                </div>
                <p v-if="error" class="text-sm text-destructive" role="alert">{{ error }}</p>
                <Button type="submit" class="w-fit" :disabled="form.processing" :aria-busy="form.processing">
                    <Spinner v-if="form.processing" />
                    Simpan anggota
                </Button>
            </form>
        </CardContent>
    </Card>

    <ConfirmDialog
        v-model:open="asking"
        title="Keluarkan dari komite?"
        :description="`${removing?.name} tidak lagi bisa mengalibrasi siklus ini. Perubahan yang sudah dibuat tetap.`"
        confirm-label="Keluarkan"
        destructive
        :processing="busy"
        @confirm="remove"
    />
</template>
