<script setup lang="ts">
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { Spinner } from '@/shared/components/ui/spinner';
import { useWatchSettings } from '../composables/useSettings';
import { LIMITS } from '../schemas/settings';
import type { WatchSettings } from '../types';

/**
 * The numbers of the rules of unusual access and the working day an export is judged by. It starts from
 * what is kept; "Pakai nilai bawaan" fills in the code's, and nothing changes until it is saved.
 */
const props = defineProps<{
    tenant: string;
    settings: WatchSettings;
    defaults: WatchSettings;
    errors?: Record<string, string | undefined>;
}>();

const { form, problems, useDefaults, save } = useWatchSettings(props.tenant, props.settings, props.defaults);
const problem = (field: keyof WatchSettings) =>
    problems.value[field] ?? (form.errors as Record<string, string | undefined>)[field] ?? props.errors?.[field];
const range = (field: keyof typeof LIMITS) => `Antara ${LIMITS[field][0]} dan ${LIMITS[field][1]}.`;
const standard = (field: keyof WatchSettings) => `Nilai bawaan: ${props.defaults[field]}. `;
</script>

<template>
    <form novalidate class="flex flex-col gap-6" @submit.prevent="save()">
        <Card data-tour="lonjakan">
            <CardHeader>
                <h2 class="text-base font-medium">Lonjakan akses</h2>
                <CardDescription>
                    Satu orang membuka atau mengekspor sekian baris dalam sekian menit: dianggap lonjakan.
                </CardDescription>
            </CardHeader>
            <CardContent class="grid gap-4 sm:grid-cols-2">
                <FormField
                    id="watch-burst-accesses"
                    v-slot="field"
                    label="Baris akses atau ekspor"
                    required
                    :error="problem('burst_accesses')"
                    :hint="`${standard('burst_accesses')}${range('burst_accesses')}`"
                >
                    <Input
                        id="watch-burst-accesses"
                        v-model="form.burst_accesses"
                        inputmode="numeric"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="watch-burst-minutes"
                    v-slot="field"
                    label="Dalam berapa menit"
                    required
                    :error="problem('burst_minutes')"
                    :hint="`${standard('burst_minutes')}${range('burst_minutes')}`"
                >
                    <Input
                        id="watch-burst-minutes"
                        v-model="form.burst_minutes"
                        inputmode="numeric"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
            </CardContent>
        </Card>

        <Card data-tour="cakupan">
            <CardHeader>
                <h2 class="text-base font-medium">Cakupan dan penolakan</h2>
                <CardDescription>
                    Berapa karyawan berbeda yang dibuka satu orang dalam sehari, dan berapa penolakan beruntun dalam
                    satu jam.
                </CardDescription>
            </CardHeader>
            <CardContent class="grid gap-4 sm:grid-cols-2">
                <FormField
                    id="watch-distinct-employees"
                    v-slot="field"
                    label="Karyawan berbeda dalam sehari"
                    required
                    :error="problem('distinct_employees')"
                    :hint="`${standard('distinct_employees')}${range('distinct_employees')}`"
                >
                    <Input
                        id="watch-distinct-employees"
                        v-model="form.distinct_employees"
                        inputmode="numeric"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="watch-refusals"
                    v-slot="field"
                    label="Penolakan dalam satu jam"
                    required
                    :error="problem('refusals')"
                    :hint="`${standard('refusals')}${range('refusals')}`"
                >
                    <Input
                        id="watch-refusals"
                        v-model="form.refusals"
                        inputmode="numeric"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
            </CardContent>
        </Card>

        <Card data-tour="jam">
            <CardHeader>
                <h2 class="text-base font-medium">Jam kerja ekspor</h2>
                <CardDescription>
                    Ekspor data sensitif di luar jam ini membunyikan bel dan menjadi temuan. Jam dibaca menurut zona
                    waktu organisasi.
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <div class="grid gap-4 sm:grid-cols-2">
                    <FormField
                        id="watch-hours-from"
                        v-slot="field"
                        label="Jam mulai"
                        required
                        :error="problem('hours_from')"
                        :hint="`Nilai bawaan: 07:00. ${range('hours_from')}`"
                    >
                        <Input
                            id="watch-hours-from"
                            v-model="form.hours_from"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="watch-hours-until"
                        v-slot="field"
                        label="Jam selesai"
                        required
                        :error="problem('hours_until')"
                        :hint="`Nilai bawaan: 19:00. ${range('hours_until')} 24 berarti sampai tengah malam.`"
                    >
                        <Input
                            id="watch-hours-until"
                            v-model="form.hours_until"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <div class="flex items-center gap-2">
                    <Checkbox
                        id="watch-weekend-rest"
                        :model-value="form.weekend_rest"
                        @update:model-value="form.weekend_rest = $event === true"
                    />
                    <Label for="watch-weekend-rest" class="font-normal">
                        Sabtu dan Minggu di luar jam kerja (bawaan: ya)
                    </Label>
                </div>
            </CardContent>
        </Card>

        <div class="flex flex-wrap gap-2" data-tour="simpan">
            <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                <Spinner v-if="form.processing" />
                Simpan
            </Button>
            <Button type="button" variant="outline" :disabled="form.processing" @click="useDefaults()">
                Pakai nilai bawaan
            </Button>
        </div>
    </form>
</template>
