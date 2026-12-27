; Music, played by the Z80 so that the 68000 needn't think about it: four FM
; voices, two of the PSG's, and drums from its DAC. Effects are the 68000's.
;
; A program has the tune: Song to SongEnd, Z80 data for $C00.

; Gives the Z80 its program, and lets it go.
StartSound:
        move.w  #$100,Z80_BUSREQ
        move.w  #$100,Z80_RESET
.wait:  btst    #0,Z80_BUSREQ
        bne.s   .wait
        lea     Driver,a0
        lea     $A00000,a1
        move.w  #DriverEnd-Driver-1,d0
.byte:  move.b  (a0)+,(a1)+     ; (Only ever bytes: it's an 8 bit bus.)
        dbf     d0,.byte
        lea     Song,a0
        lea     $A00C00,a1
        move.w  #SongEnd-Song-1,d0
.note:  move.b  (a0)+,(a1)+
        dbf     d0,.note
        move.w  #0,Z80_RESET
        moveq   #60,d0
.reset: dbf     d0,.reset
        move.w  #0,Z80_BUSREQ
        move.w  #$100,Z80_RESET
        rts

; Starts effect d0: 1 a shot, 2 a bang, 3 a chime.
Effect: lsl.w   #2,d0
        lea     Effects-4(pc),a0
        move.l  (a0,d0.w),EffectAt
        rts
Effects: dc.l   Shoots,Bangs,Chimes
; A step a frame: a tone and its quietness, or noise and its. Tones 1 to 1023; a noise is negative.
Shoots: dc.w    90,2, 110,3, 134,4, 162,5, 195,7, 234,9, 280,11, 0
Bangs:  dc.w    -1,0, -1,1, -1,1, -2,2, -2,2, -2,3, -2,4, -2,5, -2,6, -2,7, -2,8, -2,9, -2,10, -2,11, -2,12, -2,13, 0
Chimes: dc.w    142,3, 142,4, 113,3, 113,4, 95,3, 95,4, 71,3, 71,4, 71,5, 71,6, 71,7, 71,8, 71,9, 71,10, 71,11, 71,12, 0

; The effect's next step. (The PSG's third tone, and its noise.)
PlayEffect:
        move.l  EffectAt,d0
        beq.s   .none
        move.l  d0,a0
        lea     PSG,a1
        move.b  #$DF,(a1)
        move.b  #$FF,(a1)
        move.w  (a0)+,d0
        beq.s   .over
        bmi.s   .noise
        move.w  d0,d1
        and.w   #15,d1
        or.w    #$C0,d1
        move.b  d1,(a1)
        lsr.w   #4,d0
        move.b  d0,(a1)
        move.w  (a0)+,d0
        or.w    #$D0,d0
        bra.s   .loud
.noise: neg.w   d0
        or.w    #$E4,d0
        move.b  d0,(a1)
        move.w  (a0)+,d0
        or.w    #$F0,d0
.loud:  move.b  d0,(a1)
        move.l  a0,EffectAt
.none:  rts
.over:  clr.l   EffectAt
        rts

Driver: z80
FM      equ     $4000
PSGPORT equ     $7F11
SONGAT  equ     $C00            ; its speed, where its order is, and where its patterns are
        di
        ld      sp,$2000
        ; The mixer: everything off.
        ld      hl,PSGPORT
        ld      (hl),$9F
        ld      (hl),$BF
        ld      (hl),$DF
        ld      (hl),$FF
        ld      hl,(SONGAT+1)
        ld      (Place),hl
        ld      bc,$2B80        ; the DAC, in place of voice 6
        call    Low1
        ld      bc,$2200
        call    Low1
        ld      ix,Tune         ; a sound for each voice
        ld      e,0
        call    Patch
        ld      ix,Strings
        ld      e,1
        call    Patch
        ld      ix,Deep
        ld      e,2
        call    Patch
        ld      ix,Strings
        ld      e,4
        call    Patch
        ld      bc,$2400+$2A    ; timer A: a tick is 16 ms, whatever country it's in
        call    Low1
        ld      bc,$2503
        call    Low1
        ld      bc,$2715
        call    Low1

; Round and round: a tick if it's time, and the drum's next number if there's a drum.
Loop:   ld      a,(FM)
        and     1
        call    nz,Tick
        ld      hl,(Drums)
        ld      a,h
        or      l
        jr      z,Loop
        dec     hl
        ld      (Drums),hl
        ld      hl,(DrumAt)
        ld      c,(hl)
        inc     hl
        ld      (DrumAt),hl
        ld      a,$2A
        ld      (FM),a
        ld      a,c
        ld      (FM+1),a
        ld      b,19
.wait:  djnz    .wait
        jr      Loop

Tick:   ld      bc,$2715        ; and start the next
        call    Low1
        call    Fade
        ld      hl,Wait1
        dec     (hl)
        ret     p
        ld      a,(SONGAT)
        dec     a
        ld      (hl),a
        ; The next row, or pattern, or the start again.
        ld      a,(Rows)
        dec     a
        jp      p,.same
        ld      hl,(Place)
        ld      a,(hl)
        cp      255
        jr      nz,.more
        ld      hl,(SONGAT+1)
        ld      a,(hl)
.more:  inc     hl
        ld      (Place),hl
        add     a,a
        ld      e,a
        ld      d,0
        ld      hl,(SONGAT+3)
        add     hl,de
        ld      a,(hl)
        inc     hl
        ld      h,(hl)
        ld      l,a
        ld      (RowAt),hl
        ld      a,31
.same:  ld      (Rows),a
        ld      hl,(RowAt)
        ld      e,0
        call    Voice
        ld      e,1
        call    Voice
        ld      e,2
        call    Voice
        ld      e,4
        call    Voice
        ; The twinkling: one tone, and another a little out.
        ld      a,(hl)
        inc     hl
        push    hl
        or      a
        jr      z,.drum
        add     a,a
        ld      e,a
        ld      d,0
        ld      hl,Periods-2
        add     hl,de
        ld      e,(hl)
        inc     hl
        ld      d,(hl)
        ld      c,$80
        call    Tone
        inc     de
        ld      c,$A0
        call    Tone
        ld      a,5
        ld      (Quiet1),a
.drum:  pop     hl
        ld      a,(hl)
        inc     hl
        ld      (RowAt),hl
        or      a
        ret     z
        dec     a
        ld      hl,Low
        ld      de,LowEnd-Low
        jr      z,.hit
        ld      hl,High
        ld      de,HighEnd-High
.hit:   ld      (DrumAt),hl
        ld      (Drums),de
        ret

; The PSG has nothing of its own to make notes die away.
Fade:   ld      hl,Quiet1
        ld      a,(hl)
        cp      15
        jr      nc,.off
        inc     (hl)
.off:   ld      a,(hl)
        or      $90
        ld      (PSGPORT),a
        ld      a,(hl)
        add     a,3
        cp      16
        jr      c,.fine
        ld      a,15
.fine:  or      $B0
        ld      (PSGPORT),a
        ret

; Period de to the tone whose command's c.
Tone:   ld      a,e
        and     15
        or      c
        ld      (PSGPORT),a
        push    de
        ld      a,e
        srl     d
        rra
        srl     d
        rra
        srl     a
        srl     a
        and     63
        ld      (PSGPORT),a
        pop     de
        ret

; What the row, at hl, has for voice e: 0 to 2, or 4 to 6 for the other half.
Voice:  ld      a,(hl)
        inc     hl
        or      a
        ret     z
        push    hl
        ld      c,e             ; let go
        ld      b,$28
        call    Low1
        cp      255
        jr      z,.done
        dec     a
        ld      d,0
.octave: cp     12
        jr      c,.found
        sub     12
        inc     d
        jr      .octave
.found: add     a,a
        ld      hl,Notes
        add     a,l
        ld      l,a
        jr      nc,.near
        inc     h
.near:  ld      a,d             ; the octave, and the top of the number
        inc     a
        add     a,a
        add     a,a
        add     a,a
        inc     hl
        or      (hl)
        ld      c,a
        ld      b,$A4
        call    Either
        dec     hl
        ld      c,(hl)
        ld      b,$A0
        call    Either
        ld      a,$F0
        or      e
        ld      c,a
        ld      b,$28
        call    Low1
.done:  pop     hl
        ret

; Sound ix for voice e: thirty numbers, for $30 to $90 four at a time, and $B0 and $B4.
Patch:  ld      b,$30
.each:  ld      c,(ix+0)
        inc     ix
        call    Either
        ld      a,b
        add     a,4
        ld      b,a
        cp      $A0
        jr      nz,.each
        ld      b,$B0
        ld      c,(ix+0)
        call    Either
        ld      b,$B4
        ld      c,(ix+1)

; c to register b of voice e's half, for that voice.
Either: ld      a,e
        and     3
        add     a,b
        bit     2,e
        jr      nz,.high
        ld      d,a
        call    Busy
        ld      a,d
        ld      (FM),a
        ld      a,c
        ld      (FM+1),a
        ret
.high:  ld      d,a
        call    Busy
        ld      a,d
        ld      (FM+2),a
        ld      a,c
        ld      (FM+3),a
        ret
; c to register b, which is one of a kind.
Low1:   push    af
        call    Busy
        ld      a,b
        ld      (FM),a
        ld      a,c
        ld      (FM+1),a
        pop     af
        ret
Busy:   ld      a,(FM)
        rlca
        jr      c,Busy
        ret

Place:  dw      0
RowAt:  dw      0
Rows:   db      0
Wait1:  db      0
Quiet1: db      15
Drums:  dw      0
DrumAt: dw      0

Notes:  dw      644,681,722,765,810,858,910,964,1021,1081,1146,1214

; Multiples and detunes, levels, attacks, decays, sustains, releases; and SSG-EG, which isn't used.
Tune:   db      $01,$72,$31,$01, 30,34,8,10, $1F,$1F,$1A,$1A, 9,8,6,6, 2,2,1,1, $36,$36,$27,$27, 0,0,0,0, $2C,$C0
Strings: db     $02,$71,$31,$01, 40,44,20,20, $14,$14,$10,$10, 4,4,3,3, 0,0,0,0, $24,$24,$25,$25, 0,0,0,0, $24,$C0
Deep:   db      $01,$00,$01,$01, 26,40,30,6, $1F,$1F,$1F,$1F, 12,9,9,7, 4,3,3,2, $47,$36,$36,$28, 0,0,0,0, $18,$C0

        include "drums.z"
; From C1 to B6.
Periods: dw     3420,3228,3047,2876,2715,2562,2419,2283,2155,2034,1920,1812
        dw      1710,1614,1524,1438,1357,1281,1209,1141,1077,1017,960,906
        dw      855,807,762,719,679,641,605,571,539,508,480,453
        dw      428,404,381,360,339,320,302,285,269,254,240,226
        dw      214,202,190,180,170,160,151,143,135,127,120,113
        dw      107,101,95,90,85,80,76,71,67,64,60,57
        endz80
DriverEnd:
        even
