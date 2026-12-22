<script setup lang="ts">
import { Trash2Icon } from '@lucide/vue';

import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { formatDate, formatRupiah } from '@/shared/lib/format';
import { useCostForm } from '../composables/useReports';
import { sourceChoices, sourceLabels } from '../schemas/labels';
import type { SourceCost } from '../types/report';

const props = defineProps<{ tenant: string; today: string; costs: SourceCost[] }>();

const { form, removal, errorOf, save, remove } = useCostForm(props.tenant, props.today);
</script>

<template>
    <Card data-tour="biaya">
        <CardHeader>
            <h2 class="text-base font-medium">Biaya per sumber</h2>
            <CardDescription>Iklan, komisi agensi, atau stan. Dipakai menghitung biaya per karyawan.</CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <form novalidate class="grid items-start gap-3 sm:grid-cols-2" @submit.prevent="save">
                <FormField id="sc-source" v-slot="field" label="Sumber" :error="errorOf('source')" required>
                    <OptionSelect
                        id="sc-source"
                        v-model="form.source"
                        class="w-full"
                        :options="[{ value: '', label: 'Pilih sumber' }, ...sourceChoices]"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="sc-amount" v-slot="field" label="Biaya (Rp)" :error="errorOf('amount')" required>
                    <Input
                        id="sc-amount"
                        v-model="form.amount"
                        inputmode="numeric"
                        maxlength="17"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="sc-date" v-slot="field" label="Tanggal" :error="errorOf('spent_on')" required>
                    <DatePicker
                        id="sc-date"
                        v-model="form.spent_on"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="sc-note" v-slot="field" label="Catatan (opsional)" :error="errorOf('note')">
                    <Input
                        id="sc-note"
                        v-model="form.note"
                        maxlength="200"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <Button type="submit" class="w-fit" :disabled="form.processing" :aria-busy="form.processing">
                    <Spinner v-if="form.processing" />
                    Catat biaya
                </Button>
            </form>

            <p v-if="!costs.length" class="text-sm text-muted-foreground">Belum ada biaya yang dicatat.</p>
            <ul v-else class="divide-y border-t">
                <li v-for="one in costs" :key="one.id" class="flex items-center justify-between gap-3 py-3 last:pb-0">
                    <span class="min-w-0 text-sm break-words">
                        <span class="font-medium">{{ sourceLabels[one.source] }}</span>
                        · {{ formatRupiah(one.amount) }}
                        <span class="block text-muted-foreground">
                            {{ formatDate(one.spent_on) }}<template v-if="one.note"> · {{ one.note }}</template>
                        </span>
                    </span>
                    <Button
                        variant="ghost"
                        size="icon-sm"
                        :aria-label="`Hapus biaya ${sourceLabels[one.source]} ${formatDate(one.spent_on)}`"
                        :disabled="removal.processing"
                        @click="remove(one.id)"
                    >
                        <Trash2Icon aria-hidden="true" />
                    </Button>
                </li>
            </ul>
        </CardContent>
    </Card>
</template>
