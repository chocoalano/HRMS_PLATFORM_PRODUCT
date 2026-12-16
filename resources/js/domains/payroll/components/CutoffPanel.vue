<script setup lang="ts">
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { OptionSelect } from '@/shared/components/ui/select';
import FormField from '@/shared/components/layout/FormField.vue';
import { useCutoff } from '../composables/usePayroll';

const props = defineProps<{ tenant: string; cutoffDay: number | null }>();

const { form, save } = useCutoff(props.tenant, props.cutoffDay);
const days = [
    { value: '', label: 'Akhir bulan (bulan kalender)' },
    ...Array.from({ length: 28 }, (_, index) => ({
        value: String(index + 1),
        label: `Tanggal ${index + 1}`,
    })),
];
</script>

<template>
    <Card class="max-w-xl">
        <CardHeader>
            <h2 class="text-base font-medium">Tanggal cut-off</h2>
            <CardDescription>
                Dengan cut-off tanggal 25, periode Desember berjalan dari 26 November sampai 25 Desember.
            </CardDescription>
        </CardHeader>
        <CardContent>
            <form novalidate class="flex flex-col gap-4" @submit.prevent="save">
                <FormField id="pay-cutoff" v-slot="field" label="Periode ditutup" :error="form.errors.cutoff_day">
                    <OptionSelect
                        id="pay-cutoff"
                        v-model="form.cutoff_day"
                        class="w-full"
                        :options="days"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <Button type="submit" variant="outline" class="self-start" :disabled="form.processing">
                    Simpan cut-off
                </Button>
            </form>
        </CardContent>
    </Card>
</template>
