<script setup lang="ts">
import { PlusIcon } from '@lucide/vue';
import { computed } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/shared/components/ui/tabs';
import { Textarea } from '@/shared/components/ui/textarea';
import { useRate, useRateTable } from '../composables/useStatutory';
import { codeHint, isRupiahKind, kindLabels, plainKinds, tableKinds } from '../schemas/labels';
import type { RateKind } from '../types';

const props = defineProps<{ tenant: string }>();

const rate = useRate(props.tenant);
const table = useRateTable(props.tenant);
const plainOptions = plainKinds.map((value) => ({
    value,
    label: kindLabels[value],
}));
const tableOptions = tableKinds.map((value) => ({
    value,
    label: kindLabels[value],
}));
const valueHint = computed(() =>
    isRupiahKind(rate.form.kind as RateKind)
        ? 'Rupiah, misalnya 12.000.000.'
        : 'Persen, misalnya 4 atau 0,24 (paling banyak dua desimal).',
);

/** A kind brings the code it usually has. */
function pickRateKind(kind: string) {
    rate.form.kind = kind;
    rate.form.code = kind === 'jkk' ? '1' : kind === 'ptkp' ? 'TK/0' : '-';
}

function pickTableKind(kind: string) {
    table.form.kind = kind;
    table.form.code = kind === 'ter' ? 'A' : '-';
}
</script>

<template>
    <Card data-tour="tambah-tarif">
        <CardHeader>
            <h2 class="text-base font-medium">Tambah tarif</h2>
            <CardDescription>
                Tarif baru berlaku sejak tanggalnya, dan tidak mengubah periode yang sudah dikunci. Tulis peraturan
                sumbernya dan centang Sudah diverifikasi hanya bila angkanya sudah Anda cocokkan dengan peraturannya.
            </CardDescription>
        </CardHeader>
        <CardContent>
            <Tabs default-value="plain" class="gap-4">
                <TabsList>
                    <TabsTrigger value="plain">Satu tarif</TabsTrigger>
                    <TabsTrigger value="table">Tabel (TER, lapisan pajak)</TabsTrigger>
                </TabsList>
                <TabsContent value="plain">
                    <form novalidate class="flex max-w-xl flex-col gap-4" @submit.prevent="rate.add">
                        <FormField id="rate-kind" v-slot="field" label="Jenis" :error="rate.form.errors.kind" required>
                            <OptionSelect
                                id="rate-kind"
                                :model-value="rate.form.kind"
                                class="w-full"
                                :options="plainOptions"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                                @update:model-value="pickRateKind(String($event))"
                            />
                        </FormField>
                        <FormField
                            id="rate-code"
                            v-slot="field"
                            label="Kode"
                            :hint="codeHint(rate.form.kind as RateKind)"
                            :error="rate.form.errors.code"
                            required
                        >
                            <Input
                                id="rate-code"
                                v-model="rate.form.code"
                                maxlength="8"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="rate-from"
                            v-slot="field"
                            label="Berlaku sejak"
                            :error="rate.form.errors.effective_from"
                            required
                        >
                            <DatePicker
                                id="rate-from"
                                v-model="rate.form.effective_from"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="rate-value"
                            v-slot="field"
                            label="Nilai"
                            :hint="valueHint"
                            :error="rate.form.errors.value"
                            required
                        >
                            <Input
                                id="rate-value"
                                v-model="rate.form.value"
                                inputmode="decimal"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="rate-source"
                            v-slot="field"
                            label="Peraturan sumber"
                            hint="Nomor peraturan dan pasalnya, misalnya Perpres 82/2018 Pasal 30."
                            :error="rate.form.errors.source"
                            required
                        >
                            <Input
                                id="rate-source"
                                v-model="rate.form.source"
                                maxlength="300"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField id="rate-note" v-slot="field" label="Catatan" :error="rate.form.errors.note">
                            <Input
                                id="rate-note"
                                v-model="rate.form.note"
                                maxlength="300"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <div class="flex items-center gap-2">
                            <Checkbox
                                id="rate-verified"
                                :model-value="rate.form.verified"
                                @update:model-value="rate.form.verified = $event === true"
                            />
                            <Label for="rate-verified" class="font-normal"
                                >Sudah diverifikasi dengan peraturannya</Label
                            >
                        </div>
                        <Button type="submit" class="self-start" :disabled="rate.form.processing">
                            <PlusIcon aria-hidden="true" />
                            Tambah tarif
                        </Button>
                    </form>
                </TabsContent>
                <TabsContent value="table">
                    <form novalidate class="flex max-w-xl flex-col gap-4" @submit.prevent="table.add">
                        <FormField
                            id="table-kind"
                            v-slot="field"
                            label="Jenis"
                            :error="table.form.errors.kind"
                            required
                        >
                            <OptionSelect
                                id="table-kind"
                                :model-value="table.form.kind"
                                class="w-full"
                                :options="tableOptions"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                                @update:model-value="pickTableKind(String($event))"
                            />
                        </FormField>
                        <FormField
                            id="table-code"
                            v-slot="field"
                            label="Kode"
                            :hint="codeHint(table.form.kind as RateKind)"
                            :error="table.form.errors.code"
                            required
                        >
                            <Input
                                id="table-code"
                                v-model="table.form.code"
                                maxlength="8"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="table-from"
                            v-slot="field"
                            label="Berlaku sejak"
                            :error="table.form.errors.effective_from"
                            required
                        >
                            <DatePicker
                                id="table-from"
                                v-model="table.form.effective_from"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="table-text"
                            v-slot="field"
                            label="Baris tabel"
                            hint="Satu baris satu lapisan: batas atas;tarif. Baris terakhir tanpa batas, misalnya 5400000;0 lalu ;34."
                            :error="table.form.errors.text"
                            required
                        >
                            <Textarea
                                id="table-text"
                                v-model="table.form.text"
                                rows="8"
                                class="font-mono"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="table-source"
                            v-slot="field"
                            label="Peraturan sumber"
                            :error="table.form.errors.source"
                            required
                        >
                            <Input
                                id="table-source"
                                v-model="table.form.source"
                                maxlength="300"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <div class="flex items-center gap-2">
                            <Checkbox
                                id="table-verified"
                                :model-value="table.form.verified"
                                @update:model-value="table.form.verified = $event === true"
                            />
                            <Label for="table-verified" class="font-normal"
                                >Sudah diverifikasi dengan peraturannya</Label
                            >
                        </div>
                        <Button type="submit" class="self-start" :disabled="table.form.processing">
                            <PlusIcon aria-hidden="true" />
                            Tambah tabel
                        </Button>
                    </form>
                </TabsContent>
            </Tabs>
        </CardContent>
    </Card>
</template>
