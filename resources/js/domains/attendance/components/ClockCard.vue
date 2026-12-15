<script setup lang="ts">
import { LogInIcon, LogOutIcon, MapPinIcon } from '@lucide/vue';
import { computed, onMounted, ref, useTemplateRef } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import type { KeptPunch } from '../composables/punchStore';
import { useClock } from '../composables/useClock';
import type { Place } from '../types';
import CameraCapture from './CameraCapture.vue';

const props = defineProps<{
    tenant: string;
    next: 'in' | 'out';
    places: Place[];
    keep: (punch: Omit<KeptPunch, 'owner'>) => Promise<void>;
}>();

const { form, fix, fixError, locating, readPosition, picture, send } = useClock(props.tenant);
const camera = useTemplateRef<InstanceType<typeof CameraCapture>>('camera');

/** Asked for once a reason has been refused for, and kept while they write it. */
const explaining = ref(false);
const errors = computed(() => form.errors as Record<string, string | undefined>);
const label = computed(() => (props.next === 'in' ? 'Absen masuk' : 'Absen pulang'));

onMounted(readPosition);

function submit() {
    send(
        props.next,
        () => {
            explaining.value = false;
            camera.value?.clear();
        },
        props.keep,
    );
}

function choose(file: File | null) {
    picture(file);
    explaining.value = false;
}

const reasonAsked = computed(() => explaining.value || Boolean(errors.value.reason));
</script>

<template>
    <Card>
        <CardHeader>
            <h2 class="text-base font-medium">{{ label }}</h2>
            <p class="text-sm text-muted-foreground">
                Lokasi Anda:
                <template v-for="(place, index) in places" :key="place.name">
                    {{ index ? ', ' : '' }}{{ place.name }}
                    {{ place.flexible ? '(fleksibel)' : `(radius ${place.radius_m} m)` }}
                </template>
            </p>
        </CardHeader>
        <CardContent>
            <form novalidate class="flex flex-col gap-4" @submit.prevent="submit">
                <Notice v-if="errors.punch" tone="danger">{{ errors.punch }}</Notice>

                <div class="flex flex-wrap items-center gap-2 text-sm">
                    <Spinner v-if="locating" />
                    <MapPinIcon v-else aria-hidden="true" class="size-4 text-muted-foreground" />
                    <span role="status">
                        <template v-if="locating">Membaca posisi…</template>
                        <template v-else-if="fix"
                            >Posisi terbaca, akurasi sekitar {{ Math.round(fix.accuracy) }} m.</template
                        >
                        <template v-else>{{ fixError ?? 'Posisi belum dibaca.' }}</template>
                    </span>
                    <Button type="button" size="sm" variant="ghost" :disabled="locating" @click="readPosition">
                        Baca ulang
                    </Button>
                </div>

                <CameraCapture ref="camera" @taken="choose" />
                <p v-if="errors.selfie" class="text-sm text-destructive">{{ errors.selfie }}</p>
                <p v-if="errors.latitude || errors.longitude" class="text-sm text-destructive">
                    {{ errors.latitude ?? errors.longitude }}
                </p>

                <FormField
                    v-if="reasonAsked"
                    id="punch-reason"
                    v-slot="field"
                    label="Alasan absen di luar lokasi"
                    :error="errors.reason"
                >
                    <Textarea
                        id="punch-reason"
                        v-model="form.reason"
                        maxlength="300"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                        @focus="explaining = true"
                    />
                </FormField>

                <Button
                    type="submit"
                    size="lg"
                    class="self-start"
                    :disabled="form.processing || locating || !fix || !form.selfie"
                >
                    <Spinner v-if="form.processing" />
                    <LogInIcon v-else-if="next === 'in'" aria-hidden="true" />
                    <LogOutIcon v-else aria-hidden="true" />
                    {{ form.processing ? 'Mengirim…' : label }}
                </Button>
                <p v-if="!form.selfie" class="text-sm text-muted-foreground">
                    Ambil foto selfie dulu untuk mengaktifkan tombol.
                </p>
            </form>
        </CardContent>
    </Card>
</template>
