<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { DicesIcon, PlugZapIcon } from '@lucide/vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { formatDateTime } from '@/shared/lib/format';
import { integrationsRoutes } from '../../api/routes';
import { useAccounting, useTest } from '../../composables/useAccounting';
import { randomSecret, SECRET_MIN, testSummary } from '../../schemas/labels';
import type { Endpoint } from '../../types';

const props = defineProps<{ tenant: string; endpoint: Endpoint | null; local_allowed: boolean }>();

const { form, shown, save } = useAccounting(props.tenant, props.endpoint);
const { form: testing, test } = useTest(props.tenant);

function generate() {
    form.signing_secret = randomSecret();
    shown.value = true;
}

const guide = {
    id: 'integrations-accounting',
    tour: [
        {
            target: 'alamat',
            title: 'Alamat penerima',
            text: 'Alamat https milik sistem akuntansi yang menerima serah-terima periode payroll.',
        },
        {
            target: 'rahasia',
            title: 'Rahasia penandatangan',
            text: 'Dipakai menandatangani setiap kiriman. Tersimpan terenkripsi dan tidak tampil lagi setelah disimpan.',
        },
        {
            target: 'uji',
            title: 'Uji sambungan',
            text: 'Mengirim satu pesan uji bertanda tangan. Tidak ada percobaan ulang.',
        },
    ],
    steps: [
        'Isi alamat dan rahasia, lalu simpan. Berikan rahasia yang sama kepada tim yang mengelola sistem akuntansi.',
        'Kosongkan rahasia untuk tetap memakai yang tersimpan; isi untuk menggantinya.',
        'Matikan titik ini untuk berhenti mengirim. Periode yang diserahkan saat mati tidak dikirim otomatis.',
        'Kiriman yang gagal diulang otomatis sampai enam kali, lalu masuk antrean gagal untuk dikirim ulang.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Titik akuntansi"
        description="Ke mana serah-terima periode payroll dikirim, dan rahasia yang menandatanganinya."
    />

    <div class="grid items-start gap-6 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Penerima</h2>
                <CardDescription>
                    Data gaji keluar dari aplikasi ini ke alamat ini. Pastikan alamatnya benar.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="save">
                    <FormField
                        id="accounting-url"
                        v-slot="field"
                        data-tour="alamat"
                        label="Alamat"
                        :hint="
                            local_allowed
                                ? 'Pakai https. http hanya untuk localhost saat pengembangan.'
                                : 'Harus https dan dapat dijangkau dari internet.'
                        "
                        :error="form.errors.url"
                        required
                    >
                        <Input
                            id="accounting-url"
                            v-model="form.url"
                            type="url"
                            autocomplete="off"
                            maxlength="500"
                            placeholder="https://akuntansi.contoh.co.id/hrms/events"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>

                    <div class="flex flex-col gap-2" data-tour="rahasia">
                        <FormField
                            id="accounting-secret"
                            v-slot="field"
                            label="Rahasia penandatangan"
                            :hint="
                                endpoint?.has_secret
                                    ? `Sudah tersimpan. Kosongkan untuk tetap memakainya, atau isi untuk menggantinya (paling sedikit ${SECRET_MIN} karakter).`
                                    : `Paling sedikit ${SECRET_MIN} karakter.`
                            "
                            :error="form.errors.signing_secret"
                            :required="!endpoint?.has_secret"
                        >
                            <div class="flex gap-2">
                                <Input
                                    id="accounting-secret"
                                    v-model="form.signing_secret"
                                    :type="shown ? 'text' : 'password'"
                                    autocomplete="new-password"
                                    maxlength="200"
                                    spellcheck="false"
                                    :aria-invalid="field.invalid"
                                    :aria-describedby="field.describedby"
                                />
                                <Button type="button" variant="outline" @click="generate">
                                    <DicesIcon aria-hidden="true" />
                                    Buat acak
                                </Button>
                            </div>
                        </FormField>
                        <Notice v-if="shown" tone="warning">
                            Salin rahasia ini sekarang dan berikan kepada tim akuntansi. Setelah disimpan, rahasia tidak
                            tampil lagi.
                        </Notice>
                    </div>

                    <div class="flex items-center gap-2">
                        <Checkbox
                            id="accounting-active"
                            :model-value="form.active"
                            @update:model-value="form.active = $event === true"
                        />
                        <Label for="accounting-active" class="font-normal">Kirim serah-terima ke alamat ini</Label>
                    </div>

                    <div class="flex flex-wrap gap-2">
                        <Button type="submit" :disabled="form.processing">
                            {{ form.processing ? 'Menyimpan…' : 'Simpan' }}
                        </Button>
                    </div>
                </form>
            </CardContent>
        </Card>

        <div class="flex flex-col gap-6">
            <Card data-tour="uji">
                <CardHeader>
                    <h2 class="text-base font-medium">Uji sambungan</h2>
                    <CardDescription>
                        {{
                            endpoint
                                ? testSummary(endpoint.last_test_status, endpoint.last_test_at)
                                : 'Simpan titik ini dulu.'
                        }}
                    </CardDescription>
                </CardHeader>
                <CardContent class="flex flex-col gap-3">
                    <p v-if="endpoint?.last_test_at" class="text-sm text-muted-foreground">
                        {{ formatDateTime(endpoint.last_test_at) }}
                    </p>
                    <Button
                        type="button"
                        variant="outline"
                        class="self-start"
                        :disabled="!endpoint || testing.processing"
                        @click="test"
                    >
                        <PlugZapIcon aria-hidden="true" />
                        {{ testing.processing ? 'Menguji…' : 'Kirim pesan uji' }}
                    </Button>
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <h2 class="text-base font-medium">Antrean kiriman</h2>
                    <CardDescription>Yang terkirim, menunggu, dan gagal.</CardDescription>
                </CardHeader>
                <CardContent>
                    <Link :href="integrationsRoutes.deliveries" class="text-sm underline">Buka antrean</Link>
                </CardContent>
            </Card>
        </div>
    </div>
</template>
