<script setup lang="ts">
import { PlusIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PeoplePicker from '@/shared/components/layout/PeoplePicker.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { useLeaveSetup } from '../composables/useLeaveSetup';
import { dayCount } from '../schemas/labels';
import type { LeavePerson, LeaveType } from '../types';

const props = defineProps<{ tenant: string; types: LeaveType[]; people: LeavePerson[] }>();

const { grant, give } = useLeaveSetup(props.tenant);
const counted = computed(() => props.types.filter((kind) => kind.has_balance));
const options = computed(() => counted.value.map((kind) => ({ value: String(kind.id), label: kind.name })));

/** The usual number of days comes with the type, ready to change. */
function choose(id: string) {
    grant.leave_type_id = id;
    grant.days = counted.value.find((kind) => String(kind.id) === id)?.default_days.toString() ?? '';
}

const left = (person: LeavePerson, type: number) => person.balances.find(([id]) => id === type)?.[1] ?? 0;
</script>

<template>
    <Notice v-if="!counted.length" tone="info">
        Belum ada jenis cuti yang memakai saldo. Buat dulu di tab Jenis cuti.
    </Notice>

    <div v-else class="grid items-start gap-6 xl:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Beri atau kurangi jatah</h2>
                <CardDescription>
                    Angka positif menambah saldo, negatif menguranginya. Karyawan yang belum berhak dilewati.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="give">
                    <FormField
                        id="grant-type"
                        v-slot="field"
                        label="Jenis cuti"
                        :error="grant.errors.leave_type_id"
                        required
                    >
                        <OptionSelect
                            id="grant-type"
                            class="w-full"
                            :model-value="grant.leave_type_id"
                            :options="options"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                            @update:model-value="choose"
                        />
                    </FormField>
                    <div class="grid gap-4 sm:grid-cols-[1fr_2fr]">
                        <FormField
                            id="grant-days"
                            v-slot="field"
                            label="Jumlah hari"
                            hint="Boleh setengah, misalnya 1,5."
                            :error="grant.errors.days"
                            required
                        >
                            <Input
                                id="grant-days"
                                v-model="grant.days"
                                inputmode="decimal"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="grant-note"
                            v-slot="field"
                            label="Catatan"
                            hint="Wajib bila mengurangi."
                            :error="grant.errors.note"
                        >
                            <Input
                                id="grant-note"
                                v-model="grant.note"
                                maxlength="300"
                                autocomplete="off"
                                placeholder="Misalnya Jatah 2027"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <FormField id="grant-people" label="Karyawan" :error="grant.errors.employee_ids" required>
                        <PeoplePicker id="grant-people" v-model="grant.employee_ids" :people="people" />
                    </FormField>
                    <Button type="submit" class="self-start" :disabled="grant.processing">
                        <PlusIcon aria-hidden="true" />
                        Simpan saldo
                    </Button>
                </form>
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Saldo karyawan</h2>
                <CardDescription>Saldo sebelum dikurangi pengajuan yang masih menunggu.</CardDescription>
            </CardHeader>
            <CardContent>
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Karyawan</TableHead>
                            <TableHead v-for="kind in counted" :key="kind.id" class="text-right">
                                {{ kind.name }}
                            </TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="person in people" :key="person.id">
                            <TableCell>
                                {{ person.name }}
                                <span class="block text-xs text-muted-foreground">{{ person.number }}</span>
                            </TableCell>
                            <TableCell v-for="kind in counted" :key="kind.id" class="text-right tabular-nums">
                                {{ dayCount(left(person, kind.id)) }}
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    </div>
</template>
