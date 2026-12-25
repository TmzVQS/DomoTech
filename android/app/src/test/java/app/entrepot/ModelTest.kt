package app.entrepot

import app.entrepot.data.Computer
import app.entrepot.data.LocalFile
import app.entrepot.data.Plan
import app.entrepot.data.Remote
import app.entrepot.data.Schedule
import app.entrepot.data.Source
import app.entrepot.net.Addresses
import app.entrepot.net.Pinning
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ModelTest {
    private val fp = "477df2193d54e2340000000000000000000000000000000000000000000000ab"

    @Test fun parsesPairingQr() {
        // Texte produit par l'appli bureau (pairing_uri)
        val c = Computer.parse("entrepot://jumeler?n=MacBook%20Air%20de%20Camille&h=mac-1.local&ip=192.168.1.20&p=47470&t=AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-AbCd&fp=$fp&mac=aa%3Abb%3Acc%3Add%3Aee%3Aff")
        assertNotNull(c)
        c!!
        assertEquals("MacBook Air de Camille", c.name)
        assertEquals("192.168.1.20", c.ip)
        assertEquals(47470, c.port)
        assertEquals(fp, c.fingerprint)
        assertEquals("aa:bb:cc:dd:ee:ff", c.mac)
        assertEquals(c, Computer.fromJson(c.toJson()))
        // Autres QR codes, codes abîmés
        assertNull(Computer.parse("https://example.org"))
        assertNull(Computer.parse("entrepot://jumeler?n=x&h=y&p=47470&t=court&fp=$fp"))
        assertNull(Computer.parse("entrepot://jumeler?n=x&h=y&p=0&t=AbCdEfGhIjKlMnOpQrStUvWxYz&fp=$fp"))
        assertNull(Computer.parse("entrepot://jumeler?n=x&h=y&p=47470&t=AbCdEfGhIjKlMnOpQrStUvWxYz&fp=zz"))
        // Sans IP ni MAC : accepté (Bonjour retrouvera l'ordinateur)
        assertNotNull(Computer.parse("entrepot://jumeler?h=pc.local&p=47470&t=AbCdEfGhIjKlMnOpQrStUvWxYz&fp=$fp"))
    }

    @Test fun ignoresAddressesThatCannotWork() {
        // Cas réel : le Mac annonçait « fe80::1 », Photos plantait à l'ouverture
        assertEquals(listOf("192.168.1.20", "mac-1.local"), Addresses.usable(listOf("fe80::1%wlan0", "192.168.1.20", null, "192.168.1.20", "FE80::1", "mac-1.local")))
        for (h in Addresses.usable(listOf("fe80::1%wlan0", "192.168.1.20", "mac-1.local"))) okhttp3.Request.Builder().url("https://$h:47470/v1/etat").build()
        val all = listOf("fe80::1", "127.0.0.1", "10.2.0.2", "192.168.1.20").map { java.net.InetAddress.getByName(it) }
        assertEquals("192.168.1.20", Addresses.pick(all) { it.hostAddress!!.startsWith("192.168.1.") })
        assertEquals("10.2.0.2", Addresses.pick(all) { false })
        assertNull(Addresses.pick(all.take(1)) { true })
    }

    @Test fun recognisesBackupFiles() {
        assertTrue(Source.MONIVIE.accepts("Moni-vie-2026-12-03_08h30.monivie"))
        assertFalse(Source.MONIVIE.accepts("Moni-vie-2026-12-03_08h30.monivie.tmp"))
        // Moni-sport : même extension, chacun range les siennes
        assertTrue(Source.MONISPORT.accepts("Moni-sport-2026-12-03_08h30.monivie"))
        assertFalse(Source.MONIVIE.accepts("Moni-sport-2026-12-03_08h30.monivie"))
        assertFalse(Source.MONISPORT.accepts("Moni-vie-2026-12-03_08h30.monivie"))
        assertTrue(Source.MELODYX.accepts("MeloDyx-auto-2026-12-01.json"))
        assertFalse(Source.MELODYX.accepts("Nutrifood-2026-12-03.json"))
        assertTrue(Source.NUTRIFOOD.accepts("Nutrifood-2026-12-03.json"))
        assertFalse(Source.NUTRIFOOD.accepts(".Nutrifood-2026-12-03.json"))
        assertEquals(Source.NUTRIFOOD, Source.byId("nutrifood"))
    }

    @Test fun plansWhatToSend() {
        fun f(name: String, size: Long, t: Long) = LocalFile(Source.NUTRIFOOD, name, size, t, "content://$name")
        val a = f("Nutrifood-2026-12-01.json", 100, 1)
        val b = f("Nutrifood-2026-12-02.json", 200, 2)
        val c = f("Nutrifood-2026-12-03.json", 300, 3)
        val files = listOf(c, a, b)
        // Rien d'envoyé : tout, du plus ancien au plus récent
        assertEquals(listOf(a, b, c), Plan.toSend(files, emptySet(), null))
        // Déjà envoyé : rien à faire
        assertEquals(listOf(c), Plan.toSend(files, setOf(a.key, b.key), null))
        // L'ordinateur a déjà a (réinstallation du téléphone) : noté envoyé sans transfert
        val remote = listOf(Remote(a.name, 100, "x"))
        assertEquals(listOf(b, c), Plan.toSend(files, emptySet(), remote))
        assertEquals(listOf(a), Plan.alreadyThere(files, emptySet(), remote))
        // Même nom mais modifié (taille différente) : renvoyé
        val c2 = f(c.name, 350, 4)
        assertEquals(listOf(c2), Plan.toSend(listOf(c2), setOf(c.key), listOf(Remote(c.name, 300, "y"))))
    }

    @Test fun pinningAcceptsOnlyTheComputer() {
        assertEquals("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", Pinning.sha256Hex("abc".toByteArray()))
    }

    @Test fun wakeDelay() {
        val now = java.time.LocalDateTime.of(2026, 12, 3, 22, 0)
        // 3 h 05 le lendemain : 5 h 05 plus tard
        assertEquals(java.time.Duration.ofMinutes(5 * 60 + 5).toMillis(), app.entrepot.work.SyncWorker.delayUntil("03:00", now))
        val justAfter = java.time.LocalDateTime.of(2026, 12, 4, 3, 10)
        assertEquals(java.time.Duration.ofHours(23).plusMinutes(55).toMillis(), app.entrepot.work.SyncWorker.delayUntil("03:00", justAfter))
        assertNull(app.entrepot.work.SyncWorker.delayUntil("pas une heure", now))
    }

    @Test fun sendSchedule() {
        val t = { d: Int, h: Int, m: Int -> java.time.LocalDateTime.of(2026, 12, d, h, m) }
        val asap = Schedule(Schedule.Mode.ASAP)
        assertTrue(asap.allows(t(4, 9, 0), t(4, 8, 59)))
        assertFalse(Schedule(Schedule.Mode.MANUAL).allows(t(4, 9, 0), null))
        // Toutes les 3 h (marge de 10 min)
        val every = Schedule(Schedule.Mode.EVERY, everyHours = 3)
        assertTrue(every.allows(t(4, 9, 0), null))
        assertFalse(every.allows(t(4, 11, 0), t(4, 9, 0)))
        assertTrue(every.allows(t(4, 11, 52), t(4, 9, 0)))
        // Une fois par jour à partir de 20 h
        val daily = Schedule(Schedule.Mode.DAILY, fromHour = 20)
        assertFalse(daily.allows(t(4, 19, 59), null))
        assertTrue(daily.allows(t(4, 20, 5), null))
        assertTrue("envoyé hier soir : de nouveau ce soir", daily.allows(t(4, 21, 0), t(3, 22, 0)))
        assertFalse("déjà envoyé ce soir", daily.allows(t(4, 23, 0), t(4, 20, 30)))
        assertFalse("envoyé ce matin avant 20 h : attendre 20 h", daily.allows(t(4, 15, 0), t(4, 8, 0)))
        assertTrue(daily.allows(t(4, 20, 0), t(4, 8, 0)))
        assertEquals("Une fois par jour, à partir de 20 h", daily.describe())
        assertEquals(Schedule.Mode.ASAP, Schedule.Mode.byId("inconnu"))
    }
}
